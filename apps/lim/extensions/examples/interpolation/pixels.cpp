// End-to-end test of a dynamically loaded interpolation plugin, including GLES
// output. No Android player or host code involved. B is translated 16 pixels to
// the right. A correct result translates the luminance pattern by 4, 8, 12.
#include "mb_video_v2.h"
#include <EGL/egl.h>
#include <GLES3/gl3.h>
#include <cassert>
#include <cmath>
#include <cstdio>
#include <dlfcn.h>
#include <vector>

constexpr int width=640, height=384;
static unsigned pattern(int x,int y) {
    unsigned v=(unsigned(x+64)/4u+unsigned(y)/4u*163u)*0x9e3779b9u;
    v^=v>>16;
    v*=0x85ebca6bu;
    return (v^(v>>13))&255;
}
int main(int argc,char**argv) {
    assert(argc==2);
    auto d=eglGetDisplay(EGL_DEFAULT_DISPLAY);
    assert(eglInitialize(d,nullptr,nullptr));
    const EGLint attributes[]={EGL_RENDERABLE_TYPE,0x40,EGL_SURFACE_TYPE,EGL_PBUFFER_BIT,EGL_NONE};
    EGLConfig cfg{};
    EGLint count;
    assert(eglChooseConfig(d,attributes,&cfg,1,&count) && count>0);
    const EGLint surfaceArgs[]={EGL_WIDTH,4,EGL_HEIGHT,4,EGL_NONE};
    auto surface=eglCreatePbufferSurface(d,cfg,surfaceArgs);
    const EGLint ctxArgs[]={EGL_CONTEXT_CLIENT_VERSION,3,EGL_NONE};
    auto ctx=eglCreateContext(d,cfg,EGL_NO_CONTEXT,ctxArgs);
    assert(eglMakeCurrent(d,surface,surface,ctx));
    void *module=dlopen(argv[1],RTLD_NOW);
    if(!module){std::fprintf(stderr,"%s\n",dlerror());return 2;}
    auto query=reinterpret_cast<MbxQuery>(dlsym(module,"mbx_query"));
    assert(query && !query("video.frames",1,nullptr) && !query("unknown",2,nullptr));
    auto sdk=static_cast<const MbVideoV2*>(query("video.frames",2,nullptr));
    assert(sdk && sdk->abi==2 && sdk->size>=sizeof(*sdk));
    void *state=sdk->create(".",".");
    assert(state);
    GLuint textures[3]{},fbo{};
    glGenTextures(3,textures);
    std::vector<unsigned char> rgba(width*height*4,255);
    for(int i=0;i<3;i++){
        glBindTexture(GL_TEXTURE_2D,textures[i]);
        glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_LINEAR);
        glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_LINEAR);
        glTexStorage2D(GL_TEXTURE_2D,1,GL_RGBA8,width,height);
        if(i==2)break;
        for(int y=0;y<height;y++)for(int x=0;x<width;x++)
            for(int ch=0;ch<3;ch++)rgba[4*(x+y*width)+ch]=pattern(x-16*i,y);
        glTexSubImage2D(GL_TEXTURE_2D,0,0,0,width,height,GL_RGBA,GL_UNSIGNED_BYTE,rgba.data());
    }
    glGenFramebuffers(1,&fbo);
    glBindFramebuffer(GL_FRAMEBUFFER,fbo);
    glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,textures[2],0);
    char detail[96]{};
    uint32_t next=0;
    MbVideoFrame f{};
    f.size=sizeof(f); f.mode=MBV_INTERPOLATE; f.width=width; f.height=height; f.epoch=1;
    f.current_us=40000; f.previous_texture=textures[0]; f.current_texture=textures[1];
    f.output_fbo=fbo; f.next_fps=&next; f.display_hz=120; f.playback_speed=1;
    f.detail=detail; f.detail_capacity=sizeof(detail);
    assert(sdk->process(state,&f)==MBV_SKIP);
    f.deadline_ns=INT64_MAX;
    bool ok=true;
    for(int i=1;i<=3;i++){
        f.target_us=i*10000;
        assert(sdk->process(state,&f)==MBV_OK && glGetError()==GL_NO_ERROR);
        glBindFramebuffer(GL_FRAMEBUFFER,fbo);
        glReadPixels(0,0,width,height,GL_RGBA,GL_UNSIGNED_BYTE,rgba.data());
        double err=0,ref=0; int n=0;
        for(int y=48;y<height-48;y++)for(int x=64;x<width-64;x++){
            auto expected=pattern(x-4*i,y);
            err+=std::abs(int(expected)-int(rgba[4*(x+y*width)]));
            ref+=std::abs(int(expected)-int(pattern(x,y)));
            assert(rgba[4*(x+y*width)+3]==255);
            ++n;
        }
        std::printf("%s target %d px, luma MAE %.3f (unchanged %.3f)\n",detail,4*i,err/n,ref/n);
        ok&=err<ref*.4;
    }
    // Same luma, different chroma. Every intermediate target at a cut must
    // leave the host's original timeline intact, including repeated calls.
    auto paint=[&](int index, bool green, bool caption) {
        for(int y=0;y<height;y++)for(int x=0;x<width;x++) {
            auto p=&rgba[4*(x+y*width)];
            p[0]=green?0:235;
            p[1]=green?70:0;
            p[2]=0; p[3]=255;
            if(caption && y<height/10)p[0]=p[1]=p[2]=255;
        }
        glBindTexture(GL_TEXTURE_2D,textures[index]);
        glTexSubImage2D(GL_TEXTURE_2D,0,0,0,width,height,GL_RGBA,GL_UNSIGNED_BYTE,rgba.data());
    };
    paint(0,false,false);
    paint(1,true,false);
    f.epoch++;
    for(int i=1;i<=3;i++) {
        f.target_us=i*10000;
        assert(sdk->process(state,&f)==MBV_SKIP && glGetError()==GL_NO_ERROR);
    }
    // A local caption change on the next pair should still interpolate.
    paint(0,true,true);
    f.previous_texture=textures[1]; f.current_texture=textures[0];
    f.previous_us=40000; f.current_us=80000; f.target_us=60000;
    assert(sdk->process(state,&f)==MBV_OK && glGetError()==GL_NO_ERROR);
    std::puts("Cut, repeated targets, epoch change and caption recovery passed");
    sdk->destroy(state);
    dlclose(module);
    eglMakeCurrent(d,EGL_NO_SURFACE,EGL_NO_SURFACE,EGL_NO_CONTEXT);
    eglDestroyContext(d,ctx);
    eglDestroySurface(d,surface);
    eglTerminate(d);
    return ok?0:1;
}
