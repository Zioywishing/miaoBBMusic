/* Android raw hardware buffers and GLES. No application or plugin business. */
#include "miaobb_plugin.h"
#include <android/native_window.h>
#include <android/hardware_buffer.h>
#include <android/data_space.h>
#include <media/NdkImageReader.h>
#include <media/NdkImage.h>
#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <GLES3/gl3.h>
#include <GLES2/gl2ext.h>
#include <dlfcn.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <pthread.h>
#include <stdatomic.h>

typedef struct { AImageReader *reader; ANativeWindow *window; void (*wake)(void *); void *context; pthread_mutex_t mutex; _Atomic int refs; } MbbImageReader;
typedef struct {AImage *image;MbbImageReader *owner;} MbbImage;
static void image_available(void *context,AImageReader *reader) {
    (void)reader;MbbImageReader *owner=context;pthread_mutex_lock(&owner->mutex);if(owner->wake) owner->wake(owner->context);pthread_mutex_unlock(&owner->mutex);
}
MbbImageReader *mbb_image_reader_create(int width,int height,void (*wake)(void *),void *context) {
    MbbImageReader *owner=calloc(1,sizeof(*owner));if(!owner) return NULL;
    atomic_init(&owner->refs,1);pthread_mutex_init(&owner->mutex,NULL);
    if(AImageReader_newWithUsage(width,height,AIMAGE_FORMAT_PRIVATE,AHARDWAREBUFFER_USAGE_GPU_SAMPLED_IMAGE,8,&owner->reader)!=AMEDIA_OK) {free(owner);return NULL;}
    if(AImageReader_getWindow(owner->reader,&owner->window)!=AMEDIA_OK) {AImageReader_delete(owner->reader);free(owner);return NULL;}
    owner->wake=wake;owner->context=context;AImageReader_ImageListener listener={owner,image_available};AImageReader_setImageListener(owner->reader,&listener);
    return owner;
}
ANativeWindow *mbb_image_reader_window(MbbImageReader *reader) {return reader?reader->window:NULL;}
void mbb_image_reader_detach(MbbImageReader *reader) {pthread_mutex_lock(&reader->mutex);reader->wake=NULL;reader->context=NULL;pthread_mutex_unlock(&reader->mutex);}
void mbb_image_reader_destroy(MbbImageReader *reader) {if(reader && atomic_fetch_sub(&reader->refs,1)==1) {AImageReader_setImageListener(reader->reader,NULL);AImageReader_delete(reader->reader);pthread_mutex_destroy(&reader->mutex);free(reader);}}
int mbb_image_reader_acquire(MbbImageReader *reader,MbbImage **result,int *fence,MiaobbMediaInfo *info,int64_t pts_us) {
    *result=NULL;*fence=-1;AImage *image=NULL;media_status_t code=AImageReader_acquireNextImageAsync(reader->reader,&image,fence);
    if(code==AMEDIA_IMGREADER_NO_BUFFER_AVAILABLE || code==AMEDIA_IMGREADER_MAX_IMAGES_ACQUIRED) return MIAOBB_AGAIN;
    if(code!=AMEDIA_OK) return -1;
    int64_t timestamp=0;AImage_getTimestamp(image,&timestamp);
    if(timestamp/1000!=pts_us) {AImage_deleteAsync(image,*fence);*fence=-1;return MIAOBB_AGAIN;}
    AHardwareBuffer *buffer=NULL;
    if(AImage_getHardwareBuffer(image,&buffer)!=AMEDIA_OK) {AImage_deleteAsync(image,*fence);*fence=-1;return -1;}
    MbbImage *held=malloc(sizeof(*held));if(!held) {AImage_deleteAsync(image,*fence);*fence=-1;return -1;}
    held->image=image;held->owner=reader;atomic_fetch_add(&reader->refs,1);*result=held;
    AHardwareBuffer_Desc description;AHardwareBuffer_describe(buffer,&description);
    AImageCropRect crop;AImage_getCropRect(image,&crop);
    info->struct_size=sizeof(*info);info->kind=MIAOBB_MEDIA_VIDEO;info->memory=MIAOBB_MEMORY_ANDROID;info->format=MIAOBB_FORMAT_NATIVE;
    info->width=description.width;info->height=description.height;info->crop_rect[0]=crop.left;info->crop_rect[1]=crop.top;info->crop_rect[2]=crop.right-crop.left;info->crop_rect[3]=crop.bottom-crop.top;
    info->flags|=MIAOBB_MEDIA_PRODUCER_POOL;info->plane_count=0;info->native_handle=(uint64_t)(uintptr_t)buffer;info->ready_fence_fd=*fence;
    return MIAOBB_OK;
}
void mbb_image_release(MbbImage *image,int fence) {if(image) {AImage_deleteAsync(image->image,fence);image_available(image->owner,NULL);mbb_image_reader_destroy(image->owner);free(image);}else if(fence>=0) close(fence);}
int mbb_hardware_allocate(MiaobbMediaInfo *info,AHardwareBuffer **result) {
    AHardwareBuffer_Desc description={0};description.width=info->width;description.height=info->height;description.layers=1;
    description.format=info->format==MIAOBB_FORMAT_RGBA_F16?AHARDWAREBUFFER_FORMAT_R16G16B16A16_FLOAT:AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM;
    if(info->format!=MIAOBB_FORMAT_RGBA && info->format!=MIAOBB_FORMAT_RGBA_F16) return MIAOBB_UNSUPPORTED;
    description.usage=AHARDWAREBUFFER_USAGE_GPU_SAMPLED_IMAGE|AHARDWAREBUFFER_USAGE_GPU_COLOR_OUTPUT;
    int code=AHardwareBuffer_allocate(&description,result);if(code) return code;
    info->flags&=~MIAOBB_MEDIA_PRODUCER_POOL;info->memory=MIAOBB_MEMORY_ANDROID;info->native_handle=(uint64_t)(uintptr_t)*result;info->ready_fence_fd=-1;info->plane_count=0;return 0;
}
void mbb_hardware_release(AHardwareBuffer *buffer) {if(buffer) AHardwareBuffer_release(buffer);}

typedef struct HardwarePool HardwarePool;
static HardwarePool *hardware_pool_create(void);
static void hardware_pool_close(HardwarePool *);
typedef struct {
    EGLDisplay display;EGLContext context;EGLSurface surface;EGLConfig config;ANativeWindow *window;
    PFNEGLCREATEIMAGEKHRPROC create_image;PFNEGLDESTROYIMAGEKHRPROC destroy_image;
    PFNEGLGETNATIVECLIENTBUFFERANDROIDPROC client_buffer;
    PFNGLEGLIMAGETARGETTEXTURE2DOESPROC image_texture;
    PFNEGLCREATESYNCKHRPROC create_sync;PFNEGLDESTROYSYNCKHRPROC destroy_sync;PFNEGLWAITSYNCKHRPROC wait_sync;
    PFNEGLDUPNATIVEFENCEFDANDROIDPROC duplicate_fence;
    GLuint program_2d,program_external,vao;
    int colorspace,depth;HardwarePool *pool;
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
    if(gpu->context!=EGL_NO_CONTEXT && gpu->surface!=EGL_NO_SURFACE) {
        eglMakeCurrent(gpu->display,gpu->surface,gpu->surface,gpu->context);
        if(gpu->program_2d)glDeleteProgram(gpu->program_2d);if(gpu->program_external)glDeleteProgram(gpu->program_external);if(gpu->vao)glDeleteVertexArrays(1,&gpu->vao);
    }
    eglMakeCurrent(gpu->display,EGL_NO_SURFACE,EGL_NO_SURFACE,EGL_NO_CONTEXT);
    if(gpu->surface!=EGL_NO_SURFACE)eglDestroySurface(gpu->display,gpu->surface);
    if(gpu->context!=EGL_NO_CONTEXT)eglDestroyContext(gpu->display,gpu->context);
    /* EGLDisplay is process-shared; do not terminate another execution group's display. */
    if(gpu->window)ANativeWindow_release(gpu->window);hardware_pool_close(gpu->pool);free(gpu);
}
MbbGpu *mbb_gpu_create(ANativeWindow *window) {
    MbbGpu *gpu=calloc(1,sizeof(*gpu));if(!gpu)return NULL;
    gpu->display=eglGetDisplay(EGL_DEFAULT_DISPLAY);gpu->surface=EGL_NO_SURFACE;gpu->context=EGL_NO_CONTEXT;
    if(gpu->display==EGL_NO_DISPLAY || !eglInitialize(gpu->display,NULL,NULL))goto fail;
    EGLint attributes[]={EGL_RENDERABLE_TYPE,EGL_OPENGL_ES3_BIT_KHR,EGL_SURFACE_TYPE,window?EGL_WINDOW_BIT:EGL_PBUFFER_BIT,EGL_RED_SIZE,10,EGL_GREEN_SIZE,10,EGL_BLUE_SIZE,10,EGL_ALPHA_SIZE,2,EGL_NONE};
    EGLint count=0;gpu->depth=10;
    if(!eglChooseConfig(gpu->display,attributes,&gpu->config,1,&count) || !count) {
        attributes[5]=attributes[7]=attributes[9]=attributes[11]=8;gpu->depth=8;
        if(!eglChooseConfig(gpu->display,attributes,&gpu->config,1,&count) || !count)goto fail;
    }
    const EGLint context_attributes[]={EGL_CONTEXT_CLIENT_VERSION,3,EGL_NONE};gpu->context=eglCreateContext(gpu->display,gpu->config,EGL_NO_CONTEXT,context_attributes);if(gpu->context==EGL_NO_CONTEXT)goto fail;
    if(window) {
        gpu->window=window;ANativeWindow_acquire(window);EGLint format;eglGetConfigAttrib(gpu->display,gpu->config,EGL_NATIVE_VISUAL_ID,&format);ANativeWindow_setBuffersGeometry(window,0,0,format);
        gpu->surface=eglCreateWindowSurface(gpu->display,gpu->config,window,NULL);
    }else {EGLint pbuffer[]={EGL_WIDTH,1,EGL_HEIGHT,1,EGL_NONE};gpu->surface=eglCreatePbufferSurface(gpu->display,gpu->config,pbuffer);}
    if(gpu->surface==EGL_NO_SURFACE || !eglMakeCurrent(gpu->display,gpu->surface,gpu->surface,gpu->context))goto fail;
#define EXT(field,name) gpu->field=(void *)eglGetProcAddress(name);if(!gpu->field)goto fail
    EXT(create_image,"eglCreateImageKHR");EXT(destroy_image,"eglDestroyImageKHR");EXT(client_buffer,"eglGetNativeClientBufferANDROID");EXT(image_texture,"glEGLImageTargetTexture2DOES");
    EXT(create_sync,"eglCreateSyncKHR");EXT(destroy_sync,"eglDestroySyncKHR");EXT(wait_sync,"eglWaitSyncKHR");EXT(duplicate_fence,"eglDupNativeFenceFDANDROID");
#undef EXT
    gpu->program_2d=program(0);gpu->program_external=program(1);if(!gpu->program_2d || !gpu->program_external)goto fail;
    glGenVertexArrays(1,&gpu->vao);eglSwapInterval(gpu->display,0);gpu->pool=hardware_pool_create();if(!gpu->pool)goto fail;return gpu;
fail:mbb_gpu_destroy(gpu);return NULL;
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
    if(info->memory==MIAOBB_MEMORY_ANDROID && !output && info->format==MIAOBB_FORMAT_NATIVE)*target=GL_TEXTURE_EXTERNAL_OES;
    GLuint result;glGenTextures(1,&result);glBindTexture(*target,result);glTexParameteri(*target,GL_TEXTURE_MIN_FILTER,GL_LINEAR);glTexParameteri(*target,GL_TEXTURE_MAG_FILTER,GL_LINEAR);glTexParameteri(*target,GL_TEXTURE_WRAP_S,GL_CLAMP_TO_EDGE);glTexParameteri(*target,GL_TEXTURE_WRAP_T,GL_CLAMP_TO_EDGE);
    if(info->memory==MIAOBB_MEMORY_ANDROID) {
        EGLClientBuffer buffer=gpu->client_buffer((AHardwareBuffer *)(uintptr_t)info->native_handle);EGLint attributes[]={EGL_IMAGE_PRESERVED_KHR,EGL_TRUE,EGL_NONE};
        *image=gpu->create_image(gpu->display,EGL_NO_CONTEXT,EGL_NATIVE_BUFFER_ANDROID,buffer,attributes);
        if(*image==EGL_NO_IMAGE_KHR) {glDeleteTextures(1,&result);return 0;}gpu->image_texture(*target,*image);
    }else if(info->memory==MIAOBB_MEMORY_CPU && (info->format==MIAOBB_FORMAT_RGBA || info->format==MIAOBB_FORMAT_RGBA_F16)) {
        int bytes=info->format==MIAOBB_FORMAT_RGBA?4:8;
        if(info->planes[0].stride<=0 || info->planes[0].stride%bytes) {glDeleteTextures(1,&result);return 0;}
        glPixelStorei(GL_UNPACK_ALIGNMENT,1);glPixelStorei(GL_UNPACK_ROW_LENGTH,info->planes[0].stride/bytes);
        glTexImage2D(GL_TEXTURE_2D,0,bytes==4?GL_RGBA8:GL_RGBA16F,info->width,info->height,0,GL_RGBA,bytes==4?GL_UNSIGNED_BYTE:GL_HALF_FLOAT,info->planes[0].data+info->planes[0].offset);
        glPixelStorei(GL_UNPACK_ROW_LENGTH,0);
    }else {glDeleteTextures(1,&result);return 0;}return result;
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
    }else {glBindFramebuffer(GL_FRAMEBUFFER,0);width=ANativeWindow_getWidth(gpu->window);height=ANativeWindow_getHeight(gpu->window);}
    glViewport(0,0,width,height);if(additive) {glEnable(GL_BLEND);glBlendFunc(GL_ONE,GL_ONE);}else{glDisable(GL_BLEND);}glDisable(GL_DEPTH_TEST);glDisable(GL_SCISSOR_TEST);
    GLuint shader=source_target==GL_TEXTURE_EXTERNAL_OES?gpu->program_external:gpu->program_2d;glUseProgram(shader);glActiveTexture(GL_TEXTURE0);glBindTexture(source_target,source);glUniform1i(glGetUniformLocation(shader,"source"),0);glUniform1f(glGetUniformLocation(shader,"gain"),gain);
    float x=(float)input->crop_rect[0]/input->width,y=(float)input->crop_rect[1]/input->height;
    float w=input->crop_rect[2]?(float)input->crop_rect[2]/input->width:1.0f,h=input->crop_rect[3]?(float)input->crop_rect[3]/input->height:1.0f;
    glUniform4f(glGetUniformLocation(shader,"crop"),x,output?y:y+h,w,output?h:-h);glBindVertexArray(gpu->vao);glDrawArrays(GL_TRIANGLES,0,3);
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
int mbb_gpu_present(MbbGpu *gpu,const MiaobbMediaInfo *input,int64_t presentation_ns,int *completion) {
    if(!gpu || !gpu->window)return -1;
    if(input->color_transfer==16 || input->color_transfer==18) {
        if(gpu->depth<10)return MIAOBB_UNSUPPORTED;
        int wanted=input->color_transfer==16?EGL_GL_COLORSPACE_BT2020_PQ_EXT:EGL_GL_COLORSPACE_BT2020_HLG_EXT;
        const char *extensions=eglQueryString(gpu->display,EGL_EXTENSIONS);
        const char *required=input->color_transfer==16?"EGL_EXT_gl_colorspace_bt2020_pq":"EGL_EXT_gl_colorspace_bt2020_hlg";
        if(!extensions || !strstr(extensions,required))return MIAOBB_UNSUPPORTED;
        if(gpu->colorspace!=wanted) {
            eglMakeCurrent(gpu->display,EGL_NO_SURFACE,EGL_NO_SURFACE,EGL_NO_CONTEXT);eglDestroySurface(gpu->display,gpu->surface);
            EGLint attributes[]={EGL_GL_COLORSPACE_KHR,wanted,EGL_NONE};gpu->surface=eglCreateWindowSurface(gpu->display,gpu->config,gpu->window,attributes);
            if(gpu->surface==EGL_NO_SURFACE)return MIAOBB_UNSUPPORTED;gpu->colorspace=wanted;
        }
    }else if(gpu->colorspace) {
        eglMakeCurrent(gpu->display,EGL_NO_SURFACE,EGL_NO_SURFACE,EGL_NO_CONTEXT);eglDestroySurface(gpu->display,gpu->surface);
        gpu->surface=eglCreateWindowSurface(gpu->display,gpu->config,gpu->window,NULL);gpu->colorspace=0;if(gpu->surface==EGL_NO_SURFACE)return -1;
    }
    typedef int (*SetDataSpace)(ANativeWindow *,int32_t);SetDataSpace set_data=(SetDataSpace)dlsym(RTLD_DEFAULT,"ANativeWindow_setBuffersDataSpace");
    if(set_data)set_data(gpu->window,input->color_transfer==16?ADATASPACE_BT2020_PQ:input->color_transfer==18?ADATASPACE_BT2020_HLG:ADATASPACE_BT709);
    if(!gpu->window || draw(gpu,input,NULL))return -1;
    *completion=fence(gpu);if(*completion<0)return -1;
    PFNEGLPRESENTATIONTIMEANDROIDPROC presentation=(PFNEGLPRESENTATIONTIMEANDROIDPROC)eglGetProcAddress("eglPresentationTimeANDROID");if(presentation && presentation_ns>0)presentation(gpu->display,gpu->surface,presentation_ns);
    if(!eglSwapBuffers(gpu->display,gpu->surface)) {close(*completion);*completion=-1;return -1;}return 0;
}
int mbb_gpu_context(MbbGpu *gpu,MiaobbNativeGpuContext *context) {
    if(!eglMakeCurrent(gpu->display,gpu->surface,gpu->surface,gpu->context))return -1;
    context->backend=1;context->device=(uint64_t)(uintptr_t)gpu->display;context->context=(uint64_t)(uintptr_t)gpu->context;context->surface=(uint64_t)(uintptr_t)gpu->surface;return 0;
}
int mbb_gpu_readback(MbbGpu *gpu,const MiaobbMediaInfo *input,MiaobbMediaInfo *output) {
    MiaobbMediaInfo target=*output;if(target.format==MIAOBB_FORMAT_BGRA)target.format=MIAOBB_FORMAT_RGBA;AHardwareBuffer *buffer=NULL;if(mbb_hardware_allocate(&target,&buffer))return -1;
    if(draw(gpu,input,&target)) {AHardwareBuffer_release(buffer);return -1;}
    EGLImageKHR image;GLenum texture_target;GLuint destination=texture(gpu,&target,1,&image,&texture_target),framebuffer;glGenFramebuffers(1,&framebuffer);glBindFramebuffer(GL_FRAMEBUFFER,framebuffer);glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,destination,0);
    int bytes=output->format==MIAOBB_FORMAT_RGBA_F16?8:4;glPixelStorei(GL_PACK_ALIGNMENT,1);glPixelStorei(GL_PACK_ROW_LENGTH,output->planes[0].stride/bytes);
    glReadPixels(0,0,output->width,output->height,GL_RGBA,bytes==4?GL_UNSIGNED_BYTE:GL_HALF_FLOAT,output->planes[0].data+output->planes[0].offset);
    glPixelStorei(GL_PACK_ROW_LENGTH,0);glBindFramebuffer(GL_FRAMEBUFFER,0);glDeleteFramebuffers(1,&framebuffer);glDeleteTextures(1,&destination);gpu->destroy_image(gpu->display,image);AHardwareBuffer_release(buffer);int code=glGetError()==GL_NO_ERROR?0:-1;
    if(!code && output->format==MIAOBB_FORMAT_BGRA)for(uint32_t y=0;y<output->height;y++) {uint8_t *row=output->planes[0].data+output->planes[0].offset+y*output->planes[0].stride;for(uint32_t x=0;x<output->width;x++) {uint8_t red=row[x*4];row[x*4]=row[x*4+2];row[x*4+2]=red;}}
    return code;
}

/* A group's completed allocations are reused until its GLES context closes.
 * In-flight owners keep the pool alive without retaining the GLES context. */
typedef struct PooledHardware {AHardwareBuffer *buffer;HardwarePool *pool;uint32_t width,height,format;size_t bytes;struct PooledHardware *next;} PooledHardware;
struct HardwarePool {pthread_mutex_t mutex;_Atomic int refs;int alive,count;size_t bytes;PooledHardware *head;};
static HardwarePool *hardware_pool_create(void) {HardwarePool *pool=calloc(1,sizeof(*pool));if(!pool)return NULL;pthread_mutex_init(&pool->mutex,NULL);atomic_init(&pool->refs,1);pool->alive=1;return pool;}
static void hardware_pool_release(HardwarePool *pool) {if(atomic_fetch_sub(&pool->refs,1)==1) {pthread_mutex_destroy(&pool->mutex);free(pool);}}
static void hardware_pool_close(HardwarePool *pool) {
    if(!pool)return;pthread_mutex_lock(&pool->mutex);pool->alive=0;PooledHardware *entry=pool->head;pool->head=NULL;pool->bytes=0;pool->count=0;pthread_mutex_unlock(&pool->mutex);
    while(entry) {PooledHardware *next=entry->next;AHardwareBuffer_release(entry->buffer);free(entry);entry=next;}hardware_pool_release(pool);
}
int mbb_pooled_hardware_allocate(MbbGpu *gpu,MiaobbMediaInfo *info,void **result) {
    *result=NULL;PooledHardware *owner=NULL;HardwarePool *pool=gpu->pool;pthread_mutex_lock(&pool->mutex);PooledHardware **entry=&pool->head;
    while(*entry) {if((*entry)->width==info->width && (*entry)->height==info->height && (*entry)->format==info->format) {owner=*entry;*entry=owner->next;owner->next=NULL;pool->count--;pool->bytes-=owner->bytes;break;}entry=&(*entry)->next;}
    pthread_mutex_unlock(&pool->mutex);
    if(!owner) {
        owner=calloc(1,sizeof(*owner));if(!owner)return -1;int code=mbb_hardware_allocate(info,&owner->buffer);if(code) {free(owner);return code;}
        owner->width=info->width;owner->height=info->height;owner->format=info->format;owner->bytes=(size_t)info->width*info->height*(info->format==MIAOBB_FORMAT_RGBA_F16?8:4);owner->pool=pool;
    }else {info->flags&=~MIAOBB_MEDIA_PRODUCER_POOL;info->memory=MIAOBB_MEMORY_ANDROID;info->native_handle=(uint64_t)(uintptr_t)owner->buffer;info->ready_fence_fd=-1;info->plane_count=0;}
    atomic_fetch_add(&pool->refs,1);*result=owner;return 0;
}
void mbb_pooled_hardware_release(void *pointer) {
    PooledHardware *owner=pointer;if(!owner)return;HardwarePool *pool=owner->pool;size_t limit=512u*1024*1024;if(owner->bytes>limit)limit=owner->bytes;
    pthread_mutex_lock(&pool->mutex);
    while(pool->head && (pool->count>=6 || pool->bytes+owner->bytes>limit)) {PooledHardware *old=pool->head;pool->head=old->next;pool->bytes-=old->bytes;pool->count--;AHardwareBuffer_release(old->buffer);free(old);}
    if(pool->alive) {owner->next=pool->head;pool->head=owner;pool->count++;pool->bytes+=owner->bytes;owner=NULL;}
    pthread_mutex_unlock(&pool->mutex);if(owner) {AHardwareBuffer_release(owner->buffer);free(owner);}hardware_pool_release(pool);
}

/* Exceptional ownership boundary only: finish queued work before returning an
 * error without a usable completion fence. Normal frames remain asynchronous. */
void mbb_gpu_finish(void *context) { (void)context; glFinish(); }
