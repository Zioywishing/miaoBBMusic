/* Linux group-local GLES on GBM. DRM planes and sync files stay native. */
#include "miaobb_plugin.h"
#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <GLES3/gl3.h>
#include <GLES2/gl2ext.h>
#include <dlfcn.h>
#include <fcntl.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <pthread.h>
#include <stdatomic.h>

typedef struct CachedBo {void *bo;uint32_t width,height,format;struct CachedBo *next;} CachedBo;
typedef struct {
    void *library,*device;int fd;_Atomic int refs;pthread_mutex_t mutex;CachedBo *pool;int cached;
    void (*destroy_device)(void *);void *(*create_bo)(void *,uint32_t,uint32_t,uint32_t,uint32_t);void (*destroy_bo)(void *);
    int (*plane_count)(void *);int (*plane_fd)(void *,int);uint32_t (*plane_stride)(void *,int);uint32_t (*plane_offset)(void *,int);uint64_t (*modifier)(void *);
} GbmOwner;
static void owner_release(GbmOwner *owner) {
    if(!owner || atomic_fetch_sub(&owner->refs,1)!=1)return;
    CachedBo *item=owner->pool;while(item) {CachedBo *next=item->next;owner->destroy_bo(item->bo);free(item);item=next;}
    if(owner->device)owner->destroy_device(owner->device);if(owner->fd>=0)close(owner->fd);if(owner->library)dlclose(owner->library);pthread_mutex_destroy(&owner->mutex);free(owner);
}
static GbmOwner *owner_create(void) {
    GbmOwner *owner=calloc(1,sizeof(*owner));if(!owner)return NULL;owner->fd=-1;atomic_init(&owner->refs,1);pthread_mutex_init(&owner->mutex,NULL);
    owner->library=dlopen("libgbm.so.1",RTLD_NOW|RTLD_LOCAL);if(!owner->library)goto fail;
#define GBM(field,name) owner->field=(void *)dlsym(owner->library,name);if(!owner->field)goto fail
    GBM(destroy_device,"gbm_device_destroy");GBM(create_bo,"gbm_bo_create");GBM(destroy_bo,"gbm_bo_destroy");GBM(plane_count,"gbm_bo_get_plane_count");GBM(plane_fd,"gbm_bo_get_fd_for_plane");GBM(plane_stride,"gbm_bo_get_stride_for_plane");GBM(plane_offset,"gbm_bo_get_offset");GBM(modifier,"gbm_bo_get_modifier");
#undef GBM
    void *(*create)(int)=(void *)dlsym(owner->library,"gbm_create_device");if(!create)goto fail;
    const char *path=getenv("MIAOBB_DRM_DEVICE");owner->fd=open(path?path:"/dev/dri/renderD128",O_RDWR|O_CLOEXEC);if(owner->fd<0)goto fail;
    owner->device=create(owner->fd);if(!owner->device)goto fail;return owner;
fail:owner_release(owner);return NULL;
}
typedef struct {void *bo;GbmOwner *owner;MiaobbMediaInfo info;} MbbDmaBuffer;
typedef struct {
    EGLDisplay display;EGLContext context;EGLSurface surface;EGLConfig config;GbmOwner *owner;
    PFNEGLCREATEIMAGEKHRPROC create_image;PFNEGLDESTROYIMAGEKHRPROC destroy_image;PFNGLEGLIMAGETARGETTEXTURE2DOESPROC image_texture;
    PFNEGLCREATESYNCKHRPROC create_sync;PFNEGLDESTROYSYNCKHRPROC destroy_sync;PFNEGLWAITSYNCKHRPROC wait_sync;PFNEGLDUPNATIVEFENCEFDANDROIDPROC duplicate_fence;
    GLuint program_2d,program_external,vao;
} MbbGpu;
static GLuint shader(GLenum kind,const char *source) {
    GLuint object=glCreateShader(kind);glShaderSource(object,1,&source,NULL);glCompileShader(object);GLint ok=0;glGetShaderiv(object,GL_COMPILE_STATUS,&ok);if(!ok) {glDeleteShader(object);return 0;}return object;
}
static GLuint program(int external) {
    const char *vertex="#version 300 es\nprecision highp float;out vec2 uv;uniform vec4 crop;void main(){vec2 p=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2));uv=crop.xy+p*crop.zw;gl_Position=vec4(p*2.0-1.0,0,1);}";
    const char *fragment2d="#version 300 es\nprecision highp float;in vec2 uv;uniform sampler2D source;uniform float gain;out vec4 color;void main(){color=texture(source,uv)*gain;}";
    const char *fragmentExternal="#version 300 es\n#extension GL_OES_EGL_image_external_essl3 : require\nprecision highp float;in vec2 uv;uniform samplerExternalOES source;uniform float gain;out vec4 color;void main(){color=texture(source,uv)*gain;}";
    GLuint v=shader(GL_VERTEX_SHADER,vertex),f=shader(GL_FRAGMENT_SHADER,external?fragmentExternal:fragment2d);if(!v || !f) {if(v)glDeleteShader(v);if(f)glDeleteShader(f);return 0;}
    GLuint result=glCreateProgram();glAttachShader(result,v);glAttachShader(result,f);glLinkProgram(result);glDeleteShader(v);glDeleteShader(f);GLint ok=0;glGetProgramiv(result,GL_LINK_STATUS,&ok);if(!ok) {glDeleteProgram(result);return 0;}return result;
}
void mbb_gpu_destroy(MbbGpu *gpu) {
    if(!gpu)return;
    if(gpu->context!=EGL_NO_CONTEXT && eglMakeCurrent(gpu->display,EGL_NO_SURFACE,EGL_NO_SURFACE,gpu->context)) {
        if(gpu->program_2d)glDeleteProgram(gpu->program_2d);if(gpu->program_external)glDeleteProgram(gpu->program_external);if(gpu->vao)glDeleteVertexArrays(1,&gpu->vao);
    }
    eglMakeCurrent(gpu->display,EGL_NO_SURFACE,EGL_NO_SURFACE,EGL_NO_CONTEXT);if(gpu->context!=EGL_NO_CONTEXT)eglDestroyContext(gpu->display,gpu->context);
    owner_release(gpu->owner);free(gpu);
}
MbbGpu *mbb_gpu_create(void *unused) {
    (void)unused;MbbGpu *gpu=calloc(1,sizeof(*gpu));if(!gpu)return NULL;gpu->context=EGL_NO_CONTEXT;gpu->surface=EGL_NO_SURFACE;gpu->display=EGL_NO_DISPLAY;
    gpu->owner=owner_create();if(!gpu->owner)goto fail;
    PFNEGLGETPLATFORMDISPLAYEXTPROC display=(void *)eglGetProcAddress("eglGetPlatformDisplayEXT");if(!display)goto fail;
    gpu->display=display(EGL_PLATFORM_GBM_KHR,gpu->owner->device,NULL);if(gpu->display==EGL_NO_DISPLAY || !eglInitialize(gpu->display,NULL,NULL) || !eglBindAPI(EGL_OPENGL_ES_API))goto fail;
    EGLint attributes[]={EGL_RENDERABLE_TYPE,EGL_OPENGL_ES3_BIT_KHR,EGL_RED_SIZE,8,EGL_GREEN_SIZE,8,EGL_BLUE_SIZE,8,EGL_NONE};EGLint count=0;
    if(!eglChooseConfig(gpu->display,attributes,&gpu->config,1,&count) || !count)goto fail;
    EGLint context[]={EGL_CONTEXT_CLIENT_VERSION,3,EGL_NONE};gpu->context=eglCreateContext(gpu->display,gpu->config,EGL_NO_CONTEXT,context);
    if(gpu->context==EGL_NO_CONTEXT || !eglMakeCurrent(gpu->display,EGL_NO_SURFACE,EGL_NO_SURFACE,gpu->context))goto fail;
#define EXT(field,name) gpu->field=(void *)eglGetProcAddress(name);if(!gpu->field)goto fail
    EXT(create_image,"eglCreateImageKHR");EXT(destroy_image,"eglDestroyImageKHR");EXT(image_texture,"glEGLImageTargetTexture2DOES");EXT(create_sync,"eglCreateSyncKHR");EXT(destroy_sync,"eglDestroySyncKHR");EXT(wait_sync,"eglWaitSyncKHR");EXT(duplicate_fence,"eglDupNativeFenceFDANDROID");
#undef EXT
    gpu->program_2d=program(0);gpu->program_external=program(1);if(!gpu->program_2d || !gpu->program_external)goto fail;glGenVertexArrays(1,&gpu->vao);return gpu;
fail:mbb_gpu_destroy(gpu);return NULL;
}
int mbb_drm_allocate(MbbGpu *gpu,MiaobbMediaInfo *info,MbbDmaBuffer **result) {
    if(!gpu || !info || !result || !info->width || !info->height || (info->format!=MIAOBB_FORMAT_RGBA && info->format!=MIAOBB_FORMAT_BGRA && info->format!=MIAOBB_FORMAT_RGBA_F16))return MIAOBB_UNSUPPORTED;
    *result=NULL;void *bo=NULL;GbmOwner *owner=gpu->owner;pthread_mutex_lock(&owner->mutex);CachedBo **entry=&owner->pool;
    while(*entry) {if((*entry)->width==info->width && (*entry)->height==info->height && (*entry)->format==info->format) {CachedBo *found=*entry;*entry=found->next;bo=found->bo;free(found);owner->cached--;break;}entry=&(*entry)->next;}
    pthread_mutex_unlock(&owner->mutex);
    if(!bo)bo=owner->create_bo(owner->device,info->width,info->height,info->format,4);if(!bo)return MIAOBB_UNSUPPORTED;
    int count=owner->plane_count(bo);if(count<1 || count>4) {owner->destroy_bo(bo);return MIAOBB_UNSUPPORTED;}
    MbbDmaBuffer *buffer=calloc(1,sizeof(*buffer));if(!buffer) {owner->destroy_bo(bo);return -1;}
    info->memory=MIAOBB_MEMORY_DRM;info->flags&=~MIAOBB_MEDIA_PRODUCER_POOL;info->plane_count=count;info->native_handle=0;info->ready_fence_fd=-1;
    for(int i=0;i<count;i++) {
        int fd=owner->plane_fd(bo,i);
        if(fd<0) {for(int j=0;j<i;j++)close(info->planes[j].fd);owner->destroy_bo(bo);free(buffer);return -1;}
        off_t size=lseek(fd,0,SEEK_END);lseek(fd,0,SEEK_SET);
        info->planes[i]=(MiaobbMediaPlane){.stride=owner->plane_stride(bo,i),.fd=fd,.offset=owner->plane_offset(bo,i),.modifier=owner->modifier(bo)};
        info->planes[i].length=size>0?(size_t)size:info->planes[i].offset+(size_t)info->planes[i].stride*info->height;
    }
    buffer->bo=bo;buffer->owner=owner;atomic_fetch_add(&owner->refs,1);
    buffer->info=*info;*result=buffer;return 0;
}
void mbb_drm_release(MbbDmaBuffer *buffer) {
    if(!buffer)return;GbmOwner *owner=buffer->owner;for(uint32_t i=0;i<buffer->info.plane_count;i++)close(buffer->info.planes[i].fd);CachedBo *entry=malloc(sizeof(*entry));
    pthread_mutex_lock(&owner->mutex);
    if(entry && owner->cached<6) {*entry=(CachedBo){buffer->bo,buffer->info.width,buffer->info.height,buffer->info.format,owner->pool};owner->pool=entry;owner->cached++;entry=NULL;buffer->bo=NULL;}
    pthread_mutex_unlock(&owner->mutex);free(entry);if(buffer->bo)owner->destroy_bo(buffer->bo);free(buffer);owner_release(owner);
}
static int wait_fence(MbbGpu *gpu,int fd) {
    if(fd<0)return 0;int duplicate=dup(fd);if(duplicate<0)return -1;
    EGLint attributes[]={EGL_SYNC_NATIVE_FENCE_FD_ANDROID,duplicate,EGL_NONE};EGLSyncKHR sync=gpu->create_sync(gpu->display,EGL_SYNC_NATIVE_FENCE_ANDROID,attributes);
    if(sync==EGL_NO_SYNC_KHR) {close(duplicate);return -1;}
    EGLBoolean code=gpu->wait_sync(gpu->display,sync,0);gpu->destroy_sync(gpu->display,sync);return code?0:-1;
}
static int fence(MbbGpu *gpu) {
    EGLint attributes[]={EGL_SYNC_NATIVE_FENCE_FD_ANDROID,EGL_NO_NATIVE_FENCE_FD_ANDROID,EGL_NONE};
    EGLSyncKHR sync=gpu->create_sync(gpu->display,EGL_SYNC_NATIVE_FENCE_ANDROID,attributes);if(sync==EGL_NO_SYNC_KHR)return -1;
    glFlush();int fd=gpu->duplicate_fence(gpu->display,sync);gpu->destroy_sync(gpu->display,sync);return fd;
}
static GLuint texture(MbbGpu *gpu,const MiaobbMediaInfo *info,int output,EGLImageKHR *image,GLenum *target) {
    *image=EGL_NO_IMAGE_KHR;*target=GL_TEXTURE_2D;
    if(info->memory==MIAOBB_MEMORY_DRM && !output && info->format!=MIAOBB_FORMAT_RGBA && info->format!=MIAOBB_FORMAT_BGRA && info->format!=MIAOBB_FORMAT_RGBA_F16)*target=GL_TEXTURE_EXTERNAL_OES;
    GLuint result;glGenTextures(1,&result);glBindTexture(*target,result);glTexParameteri(*target,GL_TEXTURE_MIN_FILTER,GL_LINEAR);glTexParameteri(*target,GL_TEXTURE_MAG_FILTER,GL_LINEAR);glTexParameteri(*target,GL_TEXTURE_WRAP_S,GL_CLAMP_TO_EDGE);glTexParameteri(*target,GL_TEXTURE_WRAP_T,GL_CLAMP_TO_EDGE);
    if(info->memory==MIAOBB_MEMORY_DRM) {
        if(info->plane_count>4 || !info->plane_count)goto fail;
        EGLint attributes[64];int n=0;attributes[n++]=EGL_WIDTH;attributes[n++]=info->width;attributes[n++]=EGL_HEIGHT;attributes[n++]=info->height;attributes[n++]=EGL_LINUX_DRM_FOURCC_EXT;attributes[n++]=info->format;
        const EGLint fds[]={EGL_DMA_BUF_PLANE0_FD_EXT,EGL_DMA_BUF_PLANE1_FD_EXT,EGL_DMA_BUF_PLANE2_FD_EXT,EGL_DMA_BUF_PLANE3_FD_EXT};
        const EGLint offsets[]={EGL_DMA_BUF_PLANE0_OFFSET_EXT,EGL_DMA_BUF_PLANE1_OFFSET_EXT,EGL_DMA_BUF_PLANE2_OFFSET_EXT,EGL_DMA_BUF_PLANE3_OFFSET_EXT};
        const EGLint pitches[]={EGL_DMA_BUF_PLANE0_PITCH_EXT,EGL_DMA_BUF_PLANE1_PITCH_EXT,EGL_DMA_BUF_PLANE2_PITCH_EXT,EGL_DMA_BUF_PLANE3_PITCH_EXT};
        const EGLint modifiers_lo[]={EGL_DMA_BUF_PLANE0_MODIFIER_LO_EXT,EGL_DMA_BUF_PLANE1_MODIFIER_LO_EXT,EGL_DMA_BUF_PLANE2_MODIFIER_LO_EXT,EGL_DMA_BUF_PLANE3_MODIFIER_LO_EXT};
        const EGLint modifiers_hi[]={EGL_DMA_BUF_PLANE0_MODIFIER_HI_EXT,EGL_DMA_BUF_PLANE1_MODIFIER_HI_EXT,EGL_DMA_BUF_PLANE2_MODIFIER_HI_EXT,EGL_DMA_BUF_PLANE3_MODIFIER_HI_EXT};
        const char *extensions=eglQueryString(gpu->display,EGL_EXTENSIONS);int modifiers=extensions && strstr(extensions,"EGL_EXT_image_dma_buf_import_modifiers");
        for(uint32_t i=0;i<info->plane_count;i++) {
            const MiaobbMediaPlane *plane=&info->planes[i];if(plane->offset>INT32_MAX || plane->stride>INT32_MAX || plane->stride<=0)goto fail;
            attributes[n++]=fds[i];attributes[n++]=plane->fd;attributes[n++]=offsets[i];attributes[n++]=(EGLint)plane->offset;attributes[n++]=pitches[i];attributes[n++]=(EGLint)plane->stride;
            if(modifiers && plane->modifier!=0x00ffffffffffffffULL) {attributes[n++]=modifiers_lo[i];attributes[n++]=(EGLint)plane->modifier;attributes[n++]=modifiers_hi[i];attributes[n++]=(EGLint)(plane->modifier>>32);}
            else if(plane->modifier && plane->modifier!=0x00ffffffffffffffULL)goto fail;
        }
        if(*target==GL_TEXTURE_EXTERNAL_OES) {attributes[n++]=EGL_YUV_COLOR_SPACE_HINT_EXT;attributes[n++]=info->color_matrix==9?EGL_ITU_REC2020_EXT:info->color_matrix==1?EGL_ITU_REC709_EXT:EGL_ITU_REC601_EXT;attributes[n++]=EGL_SAMPLE_RANGE_HINT_EXT;attributes[n++]=info->color_range==2?EGL_YUV_FULL_RANGE_EXT:EGL_YUV_NARROW_RANGE_EXT;}
        attributes[n++]=EGL_NONE;*image=gpu->create_image(gpu->display,EGL_NO_CONTEXT,EGL_LINUX_DMA_BUF_EXT,NULL,attributes);if(*image==EGL_NO_IMAGE_KHR)goto fail;gpu->image_texture(*target,*image);
    }else if(info->memory==MIAOBB_MEMORY_CPU && (info->format==MIAOBB_FORMAT_RGBA || info->format==MIAOBB_FORMAT_RGBA_F16)) {
        int bytes=info->format==MIAOBB_FORMAT_RGBA?4:8;if(info->planes[0].stride<=0 || info->planes[0].stride%bytes)goto fail;
        glPixelStorei(GL_UNPACK_ALIGNMENT,1);glPixelStorei(GL_UNPACK_ROW_LENGTH,info->planes[0].stride/bytes);glTexImage2D(GL_TEXTURE_2D,0,bytes==4?GL_RGBA8:GL_RGBA16F,info->width,info->height,0,GL_RGBA,bytes==4?GL_UNSIGNED_BYTE:GL_HALF_FLOAT,info->planes[0].data+info->planes[0].offset);glPixelStorei(GL_UNPACK_ROW_LENGTH,0);
    }else goto fail;return result;
fail:glDeleteTextures(1,&result);if(*image!=EGL_NO_IMAGE_KHR) {gpu->destroy_image(gpu->display,*image);*image=EGL_NO_IMAGE_KHR;}return 0;
}
static int draw_gain(MbbGpu *gpu,const MiaobbMediaInfo *input,const MiaobbMediaInfo *output,float gain,int additive) {
    if(!eglMakeCurrent(gpu->display,gpu->surface,gpu->surface,gpu->context) || wait_fence(gpu,input->ready_fence_fd))return -1;
    if(output && wait_fence(gpu,output->ready_fence_fd))return -1;
    EGLImageKHR source_image,target_image=EGL_NO_IMAGE_KHR;GLenum source_target,target;GLuint source=texture(gpu,input,0,&source_image,&source_target),destination=0,framebuffer=0;
    if(!source)return -1;
    int width,height;
    if(output) {
        destination=texture(gpu,output,1,&target_image,&target);if(!destination)goto fail;
        glGenFramebuffers(1,&framebuffer);glBindFramebuffer(GL_FRAMEBUFFER,framebuffer);glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,destination,0);
        if(glCheckFramebufferStatus(GL_FRAMEBUFFER)!=GL_FRAMEBUFFER_COMPLETE)goto fail;width=output->width;height=output->height;
    }else goto fail;
    glViewport(0,0,width,height);if(additive) {glEnable(GL_BLEND);glBlendFunc(GL_ONE,GL_ONE);}else{glDisable(GL_BLEND);}glDisable(GL_DEPTH_TEST);glDisable(GL_SCISSOR_TEST);
    GLuint shader=source_target==GL_TEXTURE_EXTERNAL_OES?gpu->program_external:gpu->program_2d;glUseProgram(shader);glActiveTexture(GL_TEXTURE0);glBindTexture(source_target,source);glUniform1i(glGetUniformLocation(shader,"source"),0);glUniform1f(glGetUniformLocation(shader,"gain"),gain);
    float x=(float)input->crop_rect[0]/input->width,y=(float)input->crop_rect[1]/input->height;
    float w=input->crop_rect[2]?(float)input->crop_rect[2]/input->width:1.0f,h=input->crop_rect[3]?(float)input->crop_rect[3]/input->height:1.0f;
    glUniform4f(glGetUniformLocation(shader,"crop"),x,y,w,h);glBindVertexArray(gpu->vao);glDrawArrays(GL_TRIANGLES,0,3);
    glBindFramebuffer(GL_FRAMEBUFFER,0);if(framebuffer)glDeleteFramebuffers(1,&framebuffer);if(destination)glDeleteTextures(1,&destination);if(target_image!=EGL_NO_IMAGE_KHR)gpu->destroy_image(gpu->display,target_image);
    glDeleteTextures(1,&source);if(source_image!=EGL_NO_IMAGE_KHR)gpu->destroy_image(gpu->display,source_image);return glGetError()==GL_NO_ERROR?0:-1;
fail:
    if(framebuffer)glDeleteFramebuffers(1,&framebuffer);if(destination)glDeleteTextures(1,&destination);if(target_image!=EGL_NO_IMAGE_KHR)gpu->destroy_image(gpu->display,target_image);
    glDeleteTextures(1,&source);if(source_image!=EGL_NO_IMAGE_KHR)gpu->destroy_image(gpu->display,source_image);return -1;
}
static int draw(MbbGpu *gpu,const MiaobbMediaInfo *input,const MiaobbMediaInfo *output) {return draw_gain(gpu,input,output,1.0f,0);}
/* Completion fence is also the release fence for every sampled input. */
int mbb_gpu_compose(MbbGpu *gpu,const MiaobbMediaInfo *inputs,const double *gains,uint32_t count,const MiaobbMediaInfo *output,int *completion) {
    if(!count)return -1;for(uint32_t i=0;i<count;i++) {if(draw_gain(gpu,&inputs[i],output,(float)gains[i],i>0))return -1;}*completion=fence(gpu);return *completion>=0?0:-1;
}
int mbb_gpu_blit(MbbGpu *gpu,const MiaobbMediaInfo *input,const MiaobbMediaInfo *output,int *completion) {
    if(draw(gpu,input,output))return -1;*completion=fence(gpu);return *completion>=0?0:-1;
}
int mbb_gpu_context(MbbGpu *gpu,MiaobbNativeGpuContext *context) {
    if(!eglMakeCurrent(gpu->display,EGL_NO_SURFACE,EGL_NO_SURFACE,gpu->context))return -1;context->backend=1;context->device=(uint64_t)(uintptr_t)gpu->display;context->context=(uint64_t)(uintptr_t)gpu->context;context->surface=0;return 0;
}
int mbb_gpu_readback(MbbGpu *gpu,const MiaobbMediaInfo *input,MiaobbMediaInfo *output) {
    MiaobbMediaInfo target=*output;target.format=output->format==MIAOBB_FORMAT_BGRA?MIAOBB_FORMAT_RGBA:output->format;MbbDmaBuffer *buffer=NULL;if(mbb_drm_allocate(gpu,&target,&buffer))return -1;
    if(draw(gpu,input,&target)) {mbb_drm_release(buffer);return -1;}
    EGLImageKHR image;GLenum texture_target;GLuint destination=texture(gpu,&target,1,&image,&texture_target),framebuffer;if(!destination) {mbb_drm_release(buffer);return -1;}
    glGenFramebuffers(1,&framebuffer);glBindFramebuffer(GL_FRAMEBUFFER,framebuffer);glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,destination,0);
    int bytes=output->format==MIAOBB_FORMAT_RGBA_F16?8:4;glPixelStorei(GL_PACK_ALIGNMENT,1);glPixelStorei(GL_PACK_ROW_LENGTH,output->planes[0].stride/bytes);glReadPixels(0,0,output->width,output->height,GL_RGBA,bytes==4?GL_UNSIGNED_BYTE:GL_HALF_FLOAT,output->planes[0].data+output->planes[0].offset);glPixelStorei(GL_PACK_ROW_LENGTH,0);
    int code=glGetError()==GL_NO_ERROR?0:-1;glBindFramebuffer(GL_FRAMEBUFFER,0);glDeleteFramebuffers(1,&framebuffer);glDeleteTextures(1,&destination);gpu->destroy_image(gpu->display,image);mbb_drm_release(buffer);
    if(!code && output->format==MIAOBB_FORMAT_BGRA)for(uint32_t y=0;y<output->height;y++) {uint8_t *row=output->planes[0].data+output->planes[0].offset+y*output->planes[0].stride;for(uint32_t x=0;x<output->width;x++) {uint8_t blue=row[x*4];row[x*4]=row[x*4+2];row[x*4+2]=blue;}}
    return code;
}

/* Exceptional ownership boundary only: finish queued work before returning an
 * error without a usable completion fence. Normal frames remain asynchronous. */
void mbb_gpu_finish(void *context) { (void)context; glFinish(); }
