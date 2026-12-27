// The host imports only its own buffers. dlopen and author callbacks run in :mbxframes.
#include "mb_video_v2.h"
#include <android/hardware_buffer_jni.h>
#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <GLES3/gl3.h>
#include <GLES2/gl2ext.h>
#include <cmath>
#include <ctime>
#include <dlfcn.h>
#include <vector>
#include <memory>

namespace {
constexpr uint64_t kUsage = AHARDWAREBUFFER_USAGE_GPU_SAMPLED_IMAGE | AHARDWAREBUFFER_USAGE_GPU_COLOR_OUTPUT;
int64_t now() {
    timespec t{};
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec*INT64_C(1000000000)+t.tv_nsec;
}
bool bindImage(JNIEnv *env, jobject value, GLuint texture, unsigned w, unsigned h) {
    static const auto client = (PFNEGLGETNATIVECLIENTBUFFERANDROIDPROC)eglGetProcAddress("eglGetNativeClientBufferANDROID");
    static const auto create = (PFNEGLCREATEIMAGEKHRPROC)eglGetProcAddress("eglCreateImageKHR");
    static const auto destroy = (PFNEGLDESTROYIMAGEKHRPROC)eglGetProcAddress("eglDestroyImageKHR");
    static const auto attach = (PFNGLEGLIMAGETARGETTEXTURE2DOESPROC)eglGetProcAddress("glEGLImageTargetTexture2DOES");
    if (!client || !create || !destroy || !attach || !value || !texture) return false;
    auto *b = AHardwareBuffer_fromHardwareBuffer(env,value);
    if (!b) return false;
    AHardwareBuffer_Desc d{};
    AHardwareBuffer_describe(b,&d);
    if (d.format != AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM || d.layers!=1 || d.width!=w || d.height!=h
        || (d.usage & kUsage)!=kUsage || (d.usage & AHARDWAREBUFFER_USAGE_PROTECTED_CONTENT)) return false;
    const EGLint attrs[]={EGL_IMAGE_PRESERVED_KHR,EGL_TRUE,EGL_NONE};
    EGLDisplay display = eglGetCurrentDisplay();
    EGLImageKHR image = create(display,EGL_NO_CONTEXT,EGL_NATIVE_BUFFER_ANDROID,client(b),attrs);
    if (image==EGL_NO_IMAGE_KHR) return false;
    glBindTexture(GL_TEXTURE_2D,texture);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_S,GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_T,GL_CLAMP_TO_EDGE);
    attach(GL_TEXTURE_2D,image);
    destroy(display,image);
    return glGetError()==GL_NO_ERROR;
}
struct Session {
    std::vector<void*> libs;
    const MbVideoV2 *api=nullptr;
    void *state=nullptr;
    EGLDisplay display=EGL_NO_DISPLAY;
    EGLSurface pb=EGL_NO_SURFACE;
    EGLContext ctx=EGL_NO_CONTEXT;
    bool init(JNIEnv *env,jobjectArray paths,jstring assets,jstring cache) {
        display=eglGetDisplay(EGL_DEFAULT_DISPLAY);
        if (!eglInitialize(display,nullptr,nullptr)) return false;
        EGLint attrs[]={EGL_SURFACE_TYPE,EGL_PBUFFER_BIT,EGL_RENDERABLE_TYPE,EGL_OPENGL_ES3_BIT_KHR,EGL_NONE};
        EGLConfig config{};
        EGLint n=0;
        if (!eglChooseConfig(display,attrs,&config,1,&n) || !n) return false;
        EGLint version[]={EGL_CONTEXT_CLIENT_VERSION,3,EGL_NONE};
        EGLint dims[]={EGL_WIDTH,1,EGL_HEIGHT,1,EGL_NONE};
        ctx=eglCreateContext(display,config,EGL_NO_CONTEXT,version);
        pb=eglCreatePbufferSurface(display,config,dims);
        if (!ctx || !pb || !eglMakeCurrent(display,pb,pb,ctx)) return false;
        int count=env->GetArrayLength(paths);
        if (count<1) return false;
        libs.resize(count);
        for(int i=0;i<count;i++) {
            auto s=(jstring)env->GetObjectArrayElement(paths,i);
            const char *path=env->GetStringUTFChars(s,nullptr);
            if (!path) return false;
            libs[i]=dlopen(path,RTLD_NOW|RTLD_LOCAL);
            env->ReleaseStringUTFChars(s,path);
            env->DeleteLocalRef(s);
            if(!libs[i])return false;
        }
        auto entry=(MbxQuery)dlsym(libs[count-1],"mbx_query");
        api=entry ? static_cast<const MbVideoV2 *>(entry("video.frames",2,env)) : nullptr;
        if(!api || api->abi!=2 || api->size<sizeof(*api) || !api->create || !api->process || !api->destroy) return false;
        const char *a=env->GetStringUTFChars(assets,nullptr);
        if (!a) return false;
        const char *c=env->GetStringUTFChars(cache,nullptr);
        if(c) {
            state=api->create(a,c);
            env->ReleaseStringUTFChars(cache,c);
        }
        env->ReleaseStringUTFChars(assets,a);
        return state && glGetError()==GL_NO_ERROR;
    }
    ~Session(){
        if(state) api->destroy(state);
        if(display){
            eglMakeCurrent(display,EGL_NO_SURFACE,EGL_NO_SURFACE,EGL_NO_CONTEXT);
            if(pb)eglDestroySurface(display,pb);
            if(ctx)eglDestroyContext(display,ctx);
            eglTerminate(display);
        }
        for(int i=int(libs.size())-1;i>=0;--i)if(libs[i])dlclose(libs[i]);
    }
};
}
#define JNI(name) Java_com_miaobili_lim_MbxFrame##name
extern "C" JNIEXPORT jboolean JNICALL JNI(Gl_bindImage)(JNIEnv *env,jclass,jobject b,jint tex,jint w,jint h){
    return bindImage(env,b,tex,w,h);
}
extern "C" JNIEXPORT jlong JNICALL JNI(Service_open)(JNIEnv *env,jclass,jobjectArray paths,jstring assets,jstring cache){
    auto s=std::make_unique<Session>();
    return s->init(env,paths,assets,cache) ? reinterpret_cast<jlong>(s.release()) : 0;
}
extern "C" JNIEXPORT void JNICALL JNI(Service_close)(JNIEnv *,jclass,jlong ptr){
    delete reinterpret_cast<Session*>(ptr);
}
extern "C" JNIEXPORT jint JNICALL JNI(Service_process)(JNIEnv *env,jclass,jlong ptr,jint mode,
        jobject previous,jobject current,jobject output,jint w,jint h,jlong epoch,
        jlong a,jlong b,jlong at,jlong deadline,jfloatArray params,jfloat hz,jfloat speed,jlong presented,jlong missed,jbyteArray detail) {
    Session *s=reinterpret_cast<Session*>(ptr);
    if(!s || !params || w<1 || h<1 || w>4096 || h>4096 || w*h>4096*2160) return MBV_ERROR;
    if (deadline<=now()) return MBV_NOT_READY;
    int n=env->GetArrayLength(params);
    std::vector<float> storage(n);
    float *values=storage.data();
    if(n)env->GetFloatArrayRegion(params,0,n,values);
    for(int i=0;i<n;++i)if(!(values[i]>=0 && values[i]<=1))return MBV_ERROR;
    GLuint tex[3]{}, fbo{};
    glGenTextures(3,tex);
    glGenFramebuffers(1,&fbo);
    glActiveTexture(GL_TEXTURE0);
    uint32_t fps=0;
    int result=MBV_ERROR;
    if((!previous || bindImage(env,previous,tex[0],w,h)) && bindImage(env,current,tex[1],w,h)
       && bindImage(env,output,tex[2],w,h)){
        glBindFramebuffer(GL_FRAMEBUFFER,fbo);
        glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,tex[2],0);
        glBindTexture(GL_TEXTURE_2D,0);
        glViewport(0,0,w,h);
        if(glCheckFramebufferStatus(GL_FRAMEBUFFER)==GL_FRAMEBUFFER_COMPLETE){
            char info[96]{};
            MbVideoFrame frame{sizeof(frame),uint32_t(mode),uint32_t(w),uint32_t(h),
                uint64_t(epoch),a,b,at,deadline,previous?tex[0]:0,tex[1],fbo,values,uint32_t(n),
                hz,speed,uint64_t(presented),uint64_t(missed),&fps,
                previous?AHardwareBuffer_fromHardwareBuffer(env,previous):nullptr,
                AHardwareBuffer_fromHardwareBuffer(env,current),AHardwareBuffer_fromHardwareBuffer(env,output),
                info,sizeof(info)};
            result=s->api->process(s->state,&frame);
            if (info[0] && detail && env->GetArrayLength(detail)>=jsize(sizeof(info)))
                env->SetByteArrayRegion(detail,0,sizeof(info),reinterpret_cast<jbyte*>(info));
            glFinish();
            if(glGetError()!=GL_NO_ERROR)result=MBV_ERROR;
        }
    }
    glDeleteTextures(3,tex);
    glDeleteFramebuffers(1,&fbo);
    return result < 0 || result > 2 ? -1 : result | int((fps & 0xffff) << 8);
}
