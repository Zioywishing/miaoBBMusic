#include "config.h"
/* Pinned libav bridge: decoding produces borrowed raw views, never encoded intermediates. */
#include <libavformat/avformat.h>
#include <libavcodec/avcodec.h>
#include <libavutil/opt.h>
#include <libavutil/mem.h>
#include <libavutil/hwcontext.h>
#include <libavutil/hwcontext_drm.h>
#include <libavutil/pixdesc.h>
#include <libavutil/imgutils.h>
#include <libavutil/mastering_display_metadata.h>
#include "miaobb_plugin.h"
#if defined(__ANDROID__)
#include <android/native_window.h>
#include <libavutil/hwcontext_mediacodec.h>
#include <libavcodec/mediacodec.h>
#endif
#include <libswresample/swresample.h>
#include <libswscale/swscale.h>
#include <libavfilter/avfilter.h>
#include <libavfilter/buffersink.h>
#include <libavfilter/buffersrc.h>
#include <stdatomic.h>
#include <stdint.h>
#include <limits.h>
#include <string.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>

typedef struct {
    uint8_t *planes[8]; int32_t strides[8];
    int32_t kind, format, width, height, channels, sample_rate, frames;
    int64_t pts_us, duration_us;
    int32_t color_space, color_range;
} MbbFrameView;
typedef struct { _Atomic uint64_t epoch; _Atomic int stop; } MbbDecodeControl;
#if defined(__ANDROID__)
typedef struct MbbImageReader MbbImageReader;
extern MbbImageReader *mbb_image_reader_create(int,int,void (*)(void *),void *);
extern ANativeWindow *mbb_image_reader_window(MbbImageReader *);
extern void mbb_image_reader_destroy(MbbImageReader *);
extern void mbb_image_reader_detach(MbbImageReader *);
extern int mbb_image_reader_acquire(MbbImageReader *,void **,int *,MiaobbMediaInfo *,int64_t);
#endif
typedef struct {
    AVFormatContext *input; AVCodecContext *codec; AVFrame *frame; AVPacket *packet;
    SwrContext *resampler; AVChannelLayout output_layout;
    uint8_t *audio; unsigned int audio_capacity; int output_rate;
    int stream, kind, draining, codec_ended;
    int64_t audio_next_pts;
    _Atomic int cancelled;
    MbbDecodeControl *control;
    uint64_t epoch;
#if defined(__ANDROID__)
    MbbImageReader *image_reader;
#endif
} MbbDecoder;

#if defined(__linux__) && !defined(__ANDROID__) && CONFIG_VAAPI
static enum AVPixelFormat vaapi_format(AVCodecContext *codec,const enum AVPixelFormat *formats) {
    (void)codec;for(const enum AVPixelFormat *p=formats;*p!=AV_PIX_FMT_NONE;p++)if(*p==AV_PIX_FMT_VAAPI)return *p;for(const enum AVPixelFormat *p=formats;*p!=AV_PIX_FMT_NONE;p++) {const AVPixFmtDescriptor *desc=av_pix_fmt_desc_get(*p);if(desc && !(desc->flags&AV_PIX_FMT_FLAG_HWACCEL))return *p;}return AV_PIX_FMT_NONE;
}
#endif
static int interrupt(void *opaque) {
    MbbDecoder *d=opaque;
    return atomic_load(&d->cancelled) || (d->control &&
        (atomic_load(&d->control->stop) || atomic_load(&d->control->epoch)!=d->epoch));
}
void mbb_decoder_close(MbbDecoder *decoder) {
    if (!decoder) return;
    swr_free(&decoder->resampler); av_channel_layout_uninit(&decoder->output_layout);
    av_free(decoder->audio); av_packet_free(&decoder->packet); av_frame_free(&decoder->frame);
    avcodec_free_context(&decoder->codec);
#if defined(__ANDROID__)
    if(decoder->image_reader) {mbb_image_reader_detach(decoder->image_reader);mbb_image_reader_destroy(decoder->image_reader);}
#endif
    avformat_close_input(&decoder->input); av_free(decoder);
}
int mbb_decoder_open_native(const char *url, int kind, int sample_rate, int channels,
        MbbDecodeControl *control, uint64_t epoch, void *native_window, void (*wake)(void *),void *wake_context,MbbDecoder **result) {
    if (!url || !result || (kind!=0 && kind!=1) || sample_rate<0 || channels<0) return AVERROR(EINVAL);
    *result=NULL;
    MbbDecoder *d=av_mallocz(sizeof(*d)); if (!d) return AVERROR(ENOMEM);
    atomic_init(&d->cancelled,0); d->kind=kind;d->audio_next_pts=AV_NOPTS_VALUE;
    d->control=control;d->epoch=epoch;
    d->input=avformat_alloc_context();if (!d->input) {mbb_decoder_close(d);return AVERROR(ENOMEM);}
    d->input->interrupt_callback=(AVIOInterruptCB){interrupt,d};
    AVDictionary *options=NULL;
    av_dict_set(&options,"rw_timeout","10000000",0);
    int code=avformat_open_input(&d->input,url,NULL,&options);av_dict_free(&options);
    if (code<0) {mbb_decoder_close(d);return code;}
    code=avformat_find_stream_info(d->input,NULL);if (code<0) {mbb_decoder_close(d);return code;}
    const AVCodec *codec=NULL;
    d->stream=av_find_best_stream(d->input,kind==0?AVMEDIA_TYPE_AUDIO:AVMEDIA_TYPE_VIDEO,-1,-1,&codec,0);
    if (d->stream<0) {code=d->stream;mbb_decoder_close(d);return code;}
#if defined(__ANDROID__)
    if(kind==1) {
        enum AVCodecID id=d->input->streams[d->stream]->codecpar->codec_id;
        const char *name=id==AV_CODEC_ID_H264?"h264_mediacodec":id==AV_CODEC_ID_HEVC?"hevc_mediacodec":id==AV_CODEC_ID_AV1?"av1_mediacodec":NULL;
        const AVCodec *hardware=name?avcodec_find_decoder_by_name(name):NULL;
        if(hardware && d->input->streams[d->stream]->codecpar->width>0 && d->input->streams[d->stream]->codecpar->height>0) {
            codec=hardware;
            if(!native_window) {
                d->image_reader=mbb_image_reader_create(d->input->streams[d->stream]->codecpar->width,d->input->streams[d->stream]->codecpar->height,wake,wake_context);
                if(!d->image_reader) {mbb_decoder_close(d);return AVERROR(ENOMEM);}
                native_window=mbb_image_reader_window(d->image_reader);
            }
        }
    }
#endif
    d->codec=avcodec_alloc_context3(codec);
    if (!d->codec) {mbb_decoder_close(d);return AVERROR(ENOMEM);}
    code=avcodec_parameters_to_context(d->codec,d->input->streams[d->stream]->codecpar);
    AVDictionary *decoder_options=NULL;
#if defined(__ANDROID__)
    if(code>=0 && kind==1 && native_window && strstr(codec->name,"_mediacodec")) {
        d->codec->hw_device_ctx=av_hwdevice_ctx_alloc(AV_HWDEVICE_TYPE_MEDIACODEC);
        if(!d->codec->hw_device_ctx) code=AVERROR(ENOMEM);
        else {
            AVHWDeviceContext *device=(AVHWDeviceContext *)d->codec->hw_device_ctx->data;
            ((AVMediaCodecDeviceContext *)device->hwctx)->native_window=native_window;
            code=av_hwdevice_ctx_init(d->codec->hw_device_ctx);
            av_dict_set(&decoder_options,"ndk_codec","1",0);
        }
    }
#endif
#if defined(__linux__) && !defined(__ANDROID__) && CONFIG_VAAPI
    if(code>=0 && kind==1) {
        int supported=0;for(int i=0;;i++) {const AVCodecHWConfig *config=avcodec_get_hw_config(codec,i);if(!config)break;if(config->device_type==AV_HWDEVICE_TYPE_VAAPI && config->methods&AV_CODEC_HW_CONFIG_METHOD_HW_DEVICE_CTX) {supported=1;break;}}
        const char *device=getenv("MIAOBB_DRM_DEVICE");
        if(supported && av_hwdevice_ctx_create(&d->codec->hw_device_ctx,AV_HWDEVICE_TYPE_VAAPI,device?device:"/dev/dri/renderD128",NULL,0)>=0) {d->codec->get_format=vaapi_format;d->codec->extra_hw_frames=12;}
    }
#endif
    if (code>=0) code=avcodec_open2(d->codec,codec,&decoder_options);
    av_dict_free(&decoder_options);
    if (code<0) {mbb_decoder_close(d);return code;}
    d->packet=av_packet_alloc();d->frame=av_frame_alloc();
    if (!d->packet || !d->frame) {mbb_decoder_close(d);return AVERROR(ENOMEM);}
    if (kind==0) {
        d->output_rate=sample_rate?sample_rate:d->codec->sample_rate;
        av_channel_layout_default(&d->output_layout,channels?channels:d->codec->ch_layout.nb_channels);
        code=swr_alloc_set_opts2(&d->resampler,&d->output_layout,AV_SAMPLE_FMT_FLT,d->output_rate,
            &d->codec->ch_layout,d->codec->sample_fmt,d->codec->sample_rate,0,NULL);
        if (code>=0) code=swr_init(d->resampler);
        if (code<0) {mbb_decoder_close(d);return code;}
    }
    *result=d;return 0;
}
int mbb_decoder_open_control(const char *url,int kind,int rate,int channels,MbbDecodeControl *control,uint64_t epoch,MbbDecoder **result) {
    return mbb_decoder_open_native(url,kind,rate,channels,control,epoch,NULL,NULL,NULL,result);
}
int mbb_decoder_has_images(MbbDecoder *decoder) {
#if defined(__ANDROID__)
    return decoder->image_reader!=NULL;
#else
    return 0;
#endif
}
int mbb_decoder_acquire_image(MbbDecoder *decoder,void **image,int *fence,MiaobbMediaInfo *info,int64_t pts_us) {
#if defined(__ANDROID__)
    if(!decoder->image_reader)return AVERROR(ENOSYS);
    return mbb_image_reader_acquire(decoder->image_reader,image,fence,info,pts_us);
#else
    return AVERROR(ENOSYS);
#endif
}
int mbb_decoder_open(const char *url,int kind,int rate,int channels,MbbDecoder **result) {
    return mbb_decoder_open_control(url,kind,rate,channels,NULL,0,result);
}
void mbb_decoder_set_epoch(MbbDecoder *d,uint64_t epoch) {d->epoch=epoch;atomic_store(&d->cancelled,0);}
void mbb_decoder_cancel(MbbDecoder *d) {if(d) atomic_store(&d->cancelled,1);}

static int audio_view(MbbDecoder *d,MbbFrameView *view,int flush) {
    AVFrame *f=d->frame;
    int capacity=(int)av_rescale_rnd(swr_get_delay(d->resampler,d->codec->sample_rate)+(flush?0:f->nb_samples),d->output_rate,d->codec->sample_rate,AV_ROUND_UP);
    if (capacity<=0) return 0;
    size_t bytes=(size_t)capacity*d->output_layout.nb_channels*sizeof(float);
    if (bytes>UINT_MAX) return AVERROR(ENOMEM);
    av_fast_malloc(&d->audio,&d->audio_capacity,bytes);if (!d->audio) return AVERROR(ENOMEM);
    uint8_t *destination[]={d->audio};
    int samples=swr_convert(d->resampler,destination,capacity,flush?NULL:(const uint8_t **)f->extended_data,flush?0:f->nb_samples);
    if (samples<=0) return samples;
    if (d->audio_next_pts==AV_NOPTS_VALUE) {
        if (f->best_effort_timestamp==AV_NOPTS_VALUE) return AVERROR_INVALIDDATA;
        d->audio_next_pts=av_rescale_q(f->best_effort_timestamp,d->input->streams[d->stream]->time_base,(AVRational){1,d->output_rate});
    }
    view->kind=0;view->format=AV_SAMPLE_FMT_FLT;view->planes[0]=d->audio;
    view->channels=d->output_layout.nb_channels;view->sample_rate=d->output_rate;view->frames=samples;
    view->pts_us=av_rescale_q(d->audio_next_pts,(AVRational){1,d->output_rate},AV_TIME_BASE_Q);
    view->duration_us=av_rescale_q(samples,(AVRational){1,d->output_rate},AV_TIME_BASE_Q);
    d->audio_next_pts+=samples;return 1;
}
int mbb_decoder_next(MbbDecoder *d,MbbFrameView *view) {
    if (!d || !view) return AVERROR(EINVAL);
    memset(view,0,sizeof(*view));
    if (interrupt(d)) return AVERROR_EXIT;
    for (;;) {
        if (d->codec_ended) return d->kind==0?audio_view(d,view,1):0;
        int code=avcodec_receive_frame(d->codec,d->frame);
        if (code==0) {
            if (d->kind==0) {code=audio_view(d,view,0);if (code==0) continue;return code;}
            AVFrame *f=d->frame;
            if (f->best_effort_timestamp==AV_NOPTS_VALUE) return AVERROR_INVALIDDATA;
            view->kind=1;view->format=f->format;view->width=f->width;view->height=f->height;
            for (int i=0;i<8;i++) {view->planes[i]=f->data[i];view->strides[i]=f->linesize[i];}
            view->pts_us=av_rescale_q(f->best_effort_timestamp,d->input->streams[d->stream]->time_base,AV_TIME_BASE_Q);
            view->duration_us=av_rescale_q(f->duration,d->input->streams[d->stream]->time_base,AV_TIME_BASE_Q);
            if(view->duration_us<=0) {
                AVRational rate=av_guess_frame_rate(d->input,d->input->streams[d->stream],f);
                if(rate.num>0 && rate.den>0) view->duration_us=av_rescale_q(1,av_inv_q(rate),AV_TIME_BASE_Q);
            }
            view->color_space=f->colorspace;view->color_range=f->color_range;return 1;
        }
        if (code==AVERROR_EOF) {d->codec_ended=1;continue;}
        if (code!=AVERROR(EAGAIN)) return code;
        if (d->draining) return AVERROR_INVALIDDATA;
        do {code=av_read_frame(d->input,d->packet);if(code<0) break;
            if(d->packet->stream_index!=d->stream) av_packet_unref(d->packet);
            else break;
        } while(1);
        if (code==AVERROR_EOF) {d->draining=1;code=avcodec_send_packet(d->codec,NULL);}
        else if (code<0) return code;
        else {code=avcodec_send_packet(d->codec,d->packet);av_packet_unref(d->packet);}
        if (code<0 && code!=AVERROR_EOF) return code;
    }
}
int mbb_decoder_seek(MbbDecoder *d,int64_t position_us) {
    if(!d || position_us<0) return AVERROR(EINVAL);
    int64_t target=av_rescale_q(position_us,AV_TIME_BASE_Q,d->input->streams[d->stream]->time_base);
    if(d->input->pb) {d->input->pb->error=0;d->input->pb->eof_reached=0;}
    int code=avformat_seek_file(d->input,d->stream,INT64_MIN,target,target,0);
    if(code<0) return code;
    avcodec_flush_buffers(d->codec);av_packet_unref(d->packet);av_frame_unref(d->frame);
    d->draining=0;d->codec_ended=0;d->audio_next_pts=AV_NOPTS_VALUE;
    if(d->resampler) {swr_close(d->resampler);code=swr_init(d->resampler);}
    return code;
}
AVFrame *mbb_decoder_retain_video(MbbDecoder *d) {
    if(!d || d->kind!=1) return NULL;
    AVFrame *frame=av_frame_alloc();if(!frame) return NULL;
    av_frame_move_ref(frame,d->frame);return frame;
}
int mbb_video_has_hardware(AVFrame *frame) {return frame && frame->hw_frames_ctx!=NULL;}
int mbb_video_wait_hardware(AVFrame *frame) {AVFrame *mapped=av_frame_alloc();if(!mapped)return AVERROR(ENOMEM);mapped->format=AV_PIX_FMT_DRM_PRIME;int code=av_hwframe_map(mapped,frame,AV_HWFRAME_MAP_DIRECT|AV_HWFRAME_MAP_READ);av_frame_free(&mapped);return code;}
int mbb_video_is_surface(AVFrame *frame) {
#if defined(__ANDROID__)
    return frame && frame->format==AV_PIX_FMT_MEDIACODEC;
#else
    return 0;
#endif
}
int mbb_video_present_surface(AVFrame *frame) {
#if defined(__ANDROID__)
    if(!frame || frame->format!=AV_PIX_FMT_MEDIACODEC || !frame->data[3]) return AVERROR(EINVAL);
    return av_mediacodec_release_buffer((AVMediaCodecBuffer *)frame->data[3],1);
#else
    return AVERROR(ENOSYS);
#endif
}
int mbb_video_to_image(AVFrame *frame,int64_t pts_us) {
#if defined(__ANDROID__)
    if(!frame || frame->format!=AV_PIX_FMT_MEDIACODEC || !frame->data[3] || pts_us>INT64_MAX/1000 || pts_us<INT64_MIN/1000)return AVERROR(EINVAL);
    /* ImageReader is not a timed display sink. Preserve the exact content PTS
     * as its buffer timestamp; an old monotonic deadline is released promptly. */
    return av_mediacodec_render_buffer_at_time((AVMediaCodecBuffer *)frame->data[3],pts_us*1000);
#else
    return AVERROR(ENOSYS);
#endif
}
void mbb_video_release(AVFrame *frame) {av_frame_free(&frame);}
AVFrame *mbb_video_metadata_frame(int width,int height) {
    AVFrame *frame=av_frame_alloc();if(!frame)return NULL;frame->width=width;frame->height=height;frame->buf[0]=av_buffer_alloc(0);
    if(!frame->buf[0])av_frame_free(&frame);return frame;
}
AVFrame *mbb_video_clone(AVFrame *source,int writable) {
    AVFrame *copy=av_frame_clone(source);if(!copy) return NULL;
    if(writable && av_frame_make_writable(copy)<0) av_frame_free(&copy);
    return copy;
}
int mbb_video_writable(AVFrame *frame) {return av_frame_make_writable(frame);}
static uint32_t fourcc(char a,char b,char c,char d) {return (uint32_t)a|((uint32_t)b<<8)|((uint32_t)c<<16)|((uint32_t)d<<24);}
static uint32_t video_fourcc(int format) {
    switch(format) {
    case AV_PIX_FMT_RGBA:return MIAOBB_FORMAT_RGBA;
    case AV_PIX_FMT_BGRA:return MIAOBB_FORMAT_BGRA;
    case AV_PIX_FMT_RGBAF16LE:return MIAOBB_FORMAT_RGBA_F16;
    case AV_PIX_FMT_RGBA64LE:return fourcc('A','B','4','8');
    case AV_PIX_FMT_YUV420P:case AV_PIX_FMT_YUVJ420P:return fourcc('Y','U','1','2');
    case AV_PIX_FMT_YUV420P10LE:return fourcc('Y','U','1','0');
    case AV_PIX_FMT_NV12:return fourcc('N','V','1','2');
    case AV_PIX_FMT_P010LE:return fourcc('P','0','1','0');
    default:return 0;
    }
}
static int video_pixfmt(uint32_t format) {
    if(format==MIAOBB_FORMAT_RGBA) return AV_PIX_FMT_RGBA;
    if(format==MIAOBB_FORMAT_BGRA) return AV_PIX_FMT_BGRA;
    if(format==MIAOBB_FORMAT_RGBA_F16) return AV_PIX_FMT_RGBAF16LE;
    if(format==fourcc('A','B','4','8')) return AV_PIX_FMT_RGBA64LE;
    if(format==fourcc('Y','U','1','2')) return AV_PIX_FMT_YUV420P;
    if(format==fourcc('N','V','1','2')) return AV_PIX_FMT_NV12;
    if(format==fourcc('P','0','1','0')) return AV_PIX_FMT_P010LE;
    if(format==fourcc('Y','U','1','0')) return AV_PIX_FMT_YUV420P10LE;
    return AV_PIX_FMT_NONE;
}
uint32_t mbb_video_hw_fourcc(AVFrame *frame) {if(!frame || !frame->hw_frames_ctx)return 0;AVHWFramesContext *context=(AVHWFramesContext *)frame->hw_frames_ctx->data;return video_fourcc(context->sw_format);}
int mbb_video_describe(AVFrame *frame,MiaobbMediaInfo *info) {
    if(!frame || !info) return AVERROR(EINVAL);
    memset(info,0,sizeof(*info));info->struct_size=sizeof(*info);info->kind=MIAOBB_MEDIA_VIDEO;
    info->width=frame->width;info->height=frame->height;
    info->crop_rect[2]=frame->width;info->crop_rect[3]=frame->height;
    info->color_primaries=frame->color_primaries;info->color_transfer=frame->color_trc;
    info->color_matrix=frame->colorspace;info->color_range=frame->color_range;info->ready_fence_fd=-1;
    AVFrameSideData *side=av_frame_get_side_data(frame,AV_FRAME_DATA_MASTERING_DISPLAY_METADATA);
    if(side) {
        AVMasteringDisplayMetadata *m=(AVMasteringDisplayMetadata *)side->data;
        for(int c=0;c<3;c++) for(int xy=0;xy<2;xy++) info->mastering_display[c*2+xy]=av_q2d(m->display_primaries[c][xy]);
        info->mastering_display[6]=av_q2d(m->white_point[0]);info->mastering_display[7]=av_q2d(m->white_point[1]);
        info->mastering_display[8]=av_q2d(m->min_luminance);info->mastering_display[9]=av_q2d(m->max_luminance);
    }
    side=av_frame_get_side_data(frame,AV_FRAME_DATA_CONTENT_LIGHT_LEVEL);
    if(side) {AVContentLightMetadata *light=(AVContentLightMetadata *)side->data;info->content_light[0]=light->MaxCLL;info->content_light[1]=light->MaxFALL;}
    if(frame->format==AV_PIX_FMT_DRM_PRIME) {
        AVDRMFrameDescriptor *drm=(AVDRMFrameDescriptor *)frame->data[0];
        if(!drm || drm->nb_layers<1) return AVERROR_INVALIDDATA;
        info->memory=MIAOBB_MEMORY_DRM;info->format=drm->layers[0].format;info->flags|=MIAOBB_MEDIA_PRODUCER_POOL;
        if(frame->hw_frames_ctx) {AVHWFramesContext *frames=(AVHWFramesContext *)frame->hw_frames_ctx->data;uint32_t combined=video_fourcc(frames->sw_format);if(combined)info->format=combined;}
        for(int layer=0;layer<drm->nb_layers;layer++) for(int p=0;p<drm->layers[layer].nb_planes;p++) {
            if(info->plane_count>=4) return AVERROR(ENOSYS);
            AVDRMPlaneDescriptor *plane=&drm->layers[layer].planes[p];AVDRMObjectDescriptor *object=&drm->objects[plane->object_index];
            MiaobbMediaPlane *out=&info->planes[info->plane_count++];out->fd=object->fd;out->length=object->size;out->stride=plane->pitch;out->offset=plane->offset;out->modifier=object->format_modifier;
        }return 0;
    }
    const AVPixFmtDescriptor *descriptor=av_pix_fmt_desc_get(frame->format);
    if(!descriptor || descriptor->flags&AV_PIX_FMT_FLAG_HWACCEL) return AVERROR(ENOSYS);
    info->memory=MIAOBB_MEMORY_CPU;info->format=video_fourcc(frame->format);
    if(!info->format) return AVERROR(ENOSYS);
    int planes=av_pix_fmt_count_planes(frame->format);if(planes>4 || planes<1) return AVERROR(ENOSYS);
    info->plane_count=planes;
    for(int p=0;p<planes;p++) {
        int rows=(p==1 || p==2)?AV_CEIL_RSHIFT(frame->height,descriptor->log2_chroma_h):frame->height;
        ptrdiff_t stride=frame->linesize[p];uint64_t offset=stride<0?(uint64_t)(rows-1)*(-stride):0;
        info->planes[p]=(MiaobbMediaPlane){.data=frame->data[p]-offset,.length=(size_t)abs((int)stride)*rows,.stride=stride,.offset=offset,.fd=-1};
    }return 0;
}
AVFrame *mbb_video_allocate(uint32_t format,int width,int height) {
    int pixel=video_pixfmt(format);if(pixel==AV_PIX_FMT_NONE || width<=0 || height<=0) return NULL;
    AVFrame *frame=av_frame_alloc();if(!frame) return NULL;
    frame->format=pixel;frame->width=width;frame->height=height;
    if(av_frame_get_buffer(frame,32)<0) av_frame_free(&frame);return frame;
}
AVFrame *mbb_video_map_drm(AVFrame *source) {
    if(source->format==AV_PIX_FMT_DRM_PRIME) return av_frame_clone(source);
    if(!source->hw_frames_ctx) return NULL;
    AVFrame *frame=av_frame_alloc();if(!frame) return NULL;frame->format=AV_PIX_FMT_DRM_PRIME;
    int code=av_hwframe_map(frame,source,AV_HWFRAME_MAP_DIRECT);
    if(code<0) {av_frame_unref(frame);frame->format=AV_PIX_FMT_DRM_PRIME;code=av_hwframe_map(frame,source,AV_HWFRAME_MAP_DIRECT|AV_HWFRAME_MAP_READ);}
    if(code<0) {av_frame_free(&frame);return NULL;}
    av_frame_copy_props(frame,source);return frame;
}
AVFrame *mbb_video_transfer_cpu(AVFrame *source) {
    AVFrame *frame=av_frame_alloc();if(!frame)return NULL;
    if(av_hwframe_transfer_data(frame,source,0)<0) {av_frame_free(&frame);return NULL;}
    av_frame_copy_props(frame,source);return frame;
}
AVFrame *mbb_video_convert_frame(AVFrame *source,uint32_t format,int width,int height) {
    AVFrame *cpu=NULL;const AVPixFmtDescriptor *descriptor=av_pix_fmt_desc_get(source->format);
    if(descriptor && descriptor->flags&AV_PIX_FMT_FLAG_HWACCEL) {
        cpu=av_frame_alloc();if(!cpu) return NULL;
        if(av_hwframe_transfer_data(cpu,source,0)<0) {av_frame_free(&cpu);return NULL;}
        av_frame_copy_props(cpu,source);source=cpu;
    }
    AVFrame *output=mbb_video_allocate(format,width,height);if(!output) {av_frame_free(&cpu);return NULL;}
    struct SwsContext *scale=sws_getContext(source->width,source->height,source->format,width,height,output->format,SWS_BILINEAR,NULL,NULL,NULL);
    if(!scale) {av_frame_free(&cpu);av_frame_free(&output);return NULL;}
    int colorspace=source->colorspace==AVCOL_SPC_BT709?SWS_CS_ITU709:source->colorspace==AVCOL_SPC_BT2020_NCL?SWS_CS_BT2020:SWS_CS_DEFAULT;
    const int *coeff=sws_getCoefficients(colorspace);
    sws_setColorspaceDetails(scale,coeff,source->color_range==AVCOL_RANGE_JPEG,coeff,1,0,1<<16,1<<16);
    int code=sws_scale(scale,(const uint8_t *const *)source->data,source->linesize,0,source->height,output->data,output->linesize);
    sws_freeContext(scale);if(code<0) av_frame_free(&output);else {av_frame_copy_props(output,source);output->colorspace=AVCOL_SPC_RGB;output->color_range=AVCOL_RANGE_JPEG;}
    av_frame_free(&cpu);return output;
}
void mbb_video_set_info(AVFrame *frame,const MiaobbMediaInfo *info) {
    frame->color_primaries=info->color_primaries;frame->color_trc=info->color_transfer;frame->colorspace=info->color_matrix;frame->color_range=info->color_range;
    if(info->mastering_display[9]>0) {
        AVMasteringDisplayMetadata *m=av_mastering_display_metadata_create_side_data(frame);
        if(m) {
            for(int c=0;c<3;c++) for(int xy=0;xy<2;xy++) m->display_primaries[c][xy]=av_d2q(info->mastering_display[c*2+xy],1000000);
            m->white_point[0]=av_d2q(info->mastering_display[6],1000000);m->white_point[1]=av_d2q(info->mastering_display[7],1000000);
            m->min_luminance=av_d2q(info->mastering_display[8],1000000);m->max_luminance=av_d2q(info->mastering_display[9],1000000);m->has_primaries=1;m->has_luminance=1;
        }
    }
    if(info->content_light[0]) {AVContentLightMetadata *light=av_content_light_metadata_create_side_data(frame);if(light) {light->MaxCLL=info->content_light[0];light->MaxFALL=info->content_light[1];}}
}
typedef struct {struct SwsContext *scale;} MbbVideoConverter;
MbbVideoConverter *mbb_converter_create(void) {return av_mallocz(sizeof(MbbVideoConverter));}
void mbb_converter_free(MbbVideoConverter *c) {if(c) {sws_freeContext(c->scale);av_free(c);}}
int mbb_video_convert(MbbVideoConverter *c, AVFrame *frame, uint8_t *destination,
        size_t capacity,int stride,int width,int height,int rgba) {
    if(!c || !frame || !destination || width<=0 || height<=0 || stride<width*4 || capacity<(size_t)stride*height) return AVERROR(EINVAL);
    enum AVPixelFormat output=rgba?AV_PIX_FMT_RGBA:AV_PIX_FMT_BGRA;
    c->scale=sws_getCachedContext(c->scale,frame->width,frame->height,frame->format,width,height,output,SWS_BILINEAR,NULL,NULL,NULL);
    if(!c->scale) return AVERROR(ENOMEM);
    int space=frame->colorspace==AVCOL_SPC_BT709?SWS_CS_ITU709:
        frame->colorspace==AVCOL_SPC_BT2020_NCL?SWS_CS_BT2020:SWS_CS_ITU601;
    const int *coeff=sws_getCoefficients(space);
    sws_setColorspaceDetails(c->scale,coeff,frame->color_range==AVCOL_RANGE_JPEG,coeff,1,0,1<<16,1<<16);
    uint8_t *planes[]={destination,NULL,NULL,NULL};int strides[]={stride,0,0,0};
    int rows=sws_scale(c->scale,(const uint8_t *const *)frame->data,frame->linesize,0,frame->height,planes,strides);
    return rows==height?0:AVERROR_INVALIDDATA;
}
typedef struct {AVFilterGraph *graph;AVFilterContext *source,*sink;AVFrame *input,*output;int rate,channels;int64_t samples;} MbbTempo;
void mbb_tempo_free(MbbTempo *tempo) {
    if(!tempo) return;av_frame_free(&tempo->input);av_frame_free(&tempo->output);avfilter_graph_free(&tempo->graph);av_free(tempo);
}
int mbb_tempo_create(double factor,int rate,int channels,MbbTempo **result) {
    if(!result || factor<0.5 || factor>2 || rate<=0 || channels<=0) return AVERROR(EINVAL);
    *result=NULL;MbbTempo *t=av_mallocz(sizeof(*t));if(!t) return AVERROR(ENOMEM);
    t->rate=rate;t->channels=channels;t->graph=avfilter_graph_alloc();t->input=av_frame_alloc();t->output=av_frame_alloc();
    if(!t->graph || !t->input || !t->output) {mbb_tempo_free(t);return AVERROR(ENOMEM);}
    char arguments[256];AVChannelLayout layout;av_channel_layout_default(&layout,channels);
    char name[96];av_channel_layout_describe(&layout,name,sizeof(name));av_channel_layout_uninit(&layout);
    snprintf(arguments,sizeof(arguments),"time_base=1/%d:sample_rate=%d:sample_fmt=flt:channel_layout=%s",rate,rate,name);
    const AVFilter *abuffer=avfilter_get_by_name("abuffer"),*atempo=avfilter_get_by_name("atempo"),*sink=avfilter_get_by_name("abuffersink");
    if(!abuffer || !atempo || !sink) {mbb_tempo_free(t);return AVERROR_FILTER_NOT_FOUND;}
    int code=avfilter_graph_create_filter(&t->source,abuffer,"source",arguments,NULL,t->graph);
    AVFilterContext *process=NULL;snprintf(arguments,sizeof(arguments),"tempo=%.9g",factor);
    if(code>=0) code=avfilter_graph_create_filter(&process,atempo,"tempo",arguments,NULL,t->graph);
    if(code>=0) code=avfilter_graph_create_filter(&t->sink,sink,"sink",NULL,NULL,t->graph);
    if(code>=0) code=avfilter_link(t->source,0,process,0);
    if(code>=0) code=avfilter_link(process,0,t->sink,0);
    if(code>=0) code=avfilter_graph_config(t->graph,NULL);
    if(code<0) {mbb_tempo_free(t);return code;}*result=t;return 0;
}
int mbb_tempo_submit(MbbTempo *t,const float *data,int frames) {
    if(!t || frames<0 || (frames>0 && !data)) return AVERROR(EINVAL);
    if(frames==0) return av_buffersrc_add_frame_flags(t->source,NULL,0);
    AVFrame *f=t->input;av_frame_unref(f);f->format=AV_SAMPLE_FMT_FLT;f->sample_rate=t->rate;f->nb_samples=frames;
    av_channel_layout_default(&f->ch_layout,t->channels);f->pts=t->samples;
    int code=av_frame_get_buffer(f,0);if(code<0) return code;
    memcpy(f->data[0],data,(size_t)frames*t->channels*sizeof(float));t->samples+=frames;
    return av_buffersrc_add_frame_flags(t->source,f,AV_BUFFERSRC_FLAG_KEEP_REF);
}
int mbb_tempo_receive(MbbTempo *t,const float **data,int *frames) {
    if(!t || !data || !frames) return AVERROR(EINVAL);
    av_frame_unref(t->output);int code=av_buffersink_get_frame(t->sink,t->output);
    if(code==AVERROR(EAGAIN) || code==AVERROR_EOF) return 0;if(code<0) return code;
    *data=(const float *)t->output->data[0];*frames=t->output->nb_samples;return 1;
}

/* Stateful, edge-local raw PCM conversion. No resampling for matching ports. */
typedef struct {SwrContext *swr;int input_rate,input_channels,output_rate,output_channels;} MbbAudioConvert;
void mbb_audio_convert_free(MbbAudioConvert *c) {if(c) {swr_free(&c->swr);av_free(c);}}
int mbb_audio_convert_create(int input_rate,int input_channels,int output_rate,int output_channels,MbbAudioConvert **result) {
    if(!result || input_rate<=0 || output_rate<=0 || input_channels<=0 || output_channels<=0) return AVERROR(EINVAL);
    *result=NULL;MbbAudioConvert *c=av_mallocz(sizeof(*c));if(!c)return AVERROR(ENOMEM);
    c->input_rate=input_rate;c->input_channels=input_channels;c->output_rate=output_rate;c->output_channels=output_channels;
    AVChannelLayout in,out;av_channel_layout_default(&in,input_channels);av_channel_layout_default(&out,output_channels);
    int code=swr_alloc_set_opts2(&c->swr,&out,AV_SAMPLE_FMT_FLT,output_rate,&in,AV_SAMPLE_FMT_FLT,input_rate,0,NULL);
    av_channel_layout_uninit(&in);av_channel_layout_uninit(&out);
    if(code>=0)code=swr_init(c->swr);if(code<0) {mbb_audio_convert_free(c);return code;}*result=c;return 0;
}
int mbb_audio_convert_capacity(MbbAudioConvert *c,int frames) {
    if(!c || frames<0)return AVERROR(EINVAL);
    int64_t count=av_rescale_rnd(swr_get_delay(c->swr,c->input_rate)+frames,c->output_rate,c->input_rate,AV_ROUND_UP);
    return count>INT_MAX?AVERROR(ENOMEM):(int)count;
}
int mbb_audio_convert_process(MbbAudioConvert *c,const float *input,int frames,float *output,int capacity) {
    if(!c || frames<0 || capacity<0 || !output || (frames>0 && !input))return AVERROR(EINVAL);
    const uint8_t *in[]={(const uint8_t *)input};uint8_t *out[]={(uint8_t *)output};
    return swr_convert(c->swr,out,capacity,frames?in:NULL,frames);
}

int mbb_error_stream_absent(int code) { return code==AVERROR_STREAM_NOT_FOUND; }
