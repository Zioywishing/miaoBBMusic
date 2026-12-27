// All compute and quality policy lives here. Nothing in the app knows about Adreno.
#include "mb_video_v2.h"
#include <EGL/egl.h>
#include <GLES3/gl3.h>
#include <algorithm>
#include <cmath>
#include <ctime>
#include <cstdio>
#include <memory>

namespace {
using Motion = void (*)(GLuint,GLuint,GLuint);
const char *vertex = R"(#version 300 es
out highp vec2 uv;
void main() {
    uv=vec2((gl_VertexID<<1)&2, gl_VertexID&2);
    gl_Position=vec4(2.*uv-1.,0.,1.);
})";
const char *gray = R"(#version 300 es
precision highp float;
in vec2 uv;
uniform sampler2D tex0;
out vec4 color;
void main(){color=vec4(dot(texture(tex0,uv).rgb,vec3(.2126,.7152,.0722)),0,0,1);})";
// Portable GLES 3 fallback. Search a coarse grid then refine to one luma pixel.
// Encode flow in RGBA8 so the fallback does not need float color attachments.
const char *match = R"(#version 300 es
precision highp float;
in vec2 uv;
uniform highp sampler2D tex0,tex1;
out vec4 color;
void main(){
    vec2 p=1./vec2(textureSize(tex0,0)), best=vec2(0.);
    float cost=10.;
    for(int pass=0;pass<2;pass++){
        vec2 center=best;
        for(int y=-2;y<=2;y++)for(int x=-2;x<=2;x++){
            vec2 d=center+vec2(x,y)*(pass==0?4.:1.);
            float e=.0002*dot(d,d);
            for(int j=-1;j<=1;j++)for(int i=-1;i<=1;i++){
                vec2 u=uv+vec2(i,j)*2.*p;
                e+=abs(texture(tex0,u).r-texture(tex1,u+d*p).r);
            }
            if(e<cost){cost=e;best=d;}
        }
    }
    color=vec4((best+128.)/255.,0.,1.);
})";
// Test a sparse grid once per pair. A moving texture may change every pixel,
// so a hard cut needs both a raw change and a poor motion-compensated match.
const char *discontinuity = R"(#version 300 es
precision highp float;
in vec2 uv;
uniform highp sampler2D tex0,tex1,tex2,tex3;
uniform vec2 pixel, decode;
out vec4 color;
float distanceRGB(vec3 a, vec3 b){
    vec3 d=abs(a-b);
    return max(d.r,max(d.g,d.b));
}
void main(){
    vec2 f=texture(tex2,uv).rg*decode.x+decode.y;
    vec2 b=texture(tex3,uv).rg*decode.x+decode.y;
    vec3 a=texture(tex0,uv).rgb, z=texture(tex1,uv).rgb;
    float raw=distanceRGB(a,z);
    float err=distanceRGB(texture(tex0,uv-.5*pixel*f).rgb,
                          texture(tex1,uv-.5*pixel*b).rgb);
    color=vec4(raw,min(raw,err),0.,1.);
})";
const char *warp = R"(#version 300 es
precision highp float;
in vec2 uv;
uniform highp sampler2D tex0,tex1,tex2,tex3;
uniform vec2 pixel, decode;
uniform float phase;
out vec4 color;
void main(){
    vec2 f=texture(tex2,uv).rg*decode.x+decode.y;
    vec2 b=texture(tex3,uv).rg*decode.x+decode.y;
    vec2 u=uv-phase*pixel*f, v=uv-(1.-phase)*pixel*b;
    vec3 a=texture(tex0,u).rgb, z=texture(tex1,v).rgb;
    float err=length(f+b)/(1.+length(f)+length(b));
    float bad=max(smoothstep(.18,.55,err),smoothstep(.13,.38,length(a-z)));
    vec3 nearest=phase<.5?texture(tex0,uv).rgb:texture(tex1,uv).rgb;
    color=vec4(mix(mix(a,z,phase),nearest,bad),1.);
})";

GLuint program(const char *fragment) {
    GLuint p=glCreateProgram();
    for(GLenum type:{GL_VERTEX_SHADER,GL_FRAGMENT_SHADER}){
        const char *source=type==GL_VERTEX_SHADER ? vertex : fragment;
        GLuint shader=glCreateShader(type);
        glShaderSource(shader,1,&source,nullptr);
        glCompileShader(shader);
        glAttachShader(p,shader);
        glDeleteShader(shader);
    }
    glLinkProgram(p);
    GLint ok=0;
    glGetProgramiv(p,GL_LINK_STATUS,&ok);
    if(!ok){glDeleteProgram(p);return 0;}
    glUseProgram(p);
    for(int i=0;i<4;++i){
        char name[]="tex0";
        name[3]+=i;
        glUniform1i(glGetUniformLocation(p,name),i);
    }
    return p;
}

int64_t now(){
    timespec t{};
    clock_gettime(CLOCK_MONOTONIC,&t);
    return t.tv_sec*INT64_C(1000000000)+t.tv_nsec;
}

struct Interpolator {
    Motion motion=nullptr;
    int bx=8,by=8,w=0,h=0,scale=2;
    static constexpr int cols=16, rows=12;
    GLuint fbo=0,luma=0,blend=0,search=0,probe=0,grid=0,tex[4]{};
    bool cut=false;
    int64_t lastA=-1,lastB=-1;
    uint64_t epoch=0,missed=0;
    unsigned good=0,slow=0;
    bool init(){
        const char *ext=reinterpret_cast<const char*>(glGetString(GL_EXTENSIONS));
        if(ext && strstr(ext,"GL_QCOM_motion_estimation")){
            motion=reinterpret_cast<Motion>(eglGetProcAddress("glTexEstimateMotionQCOM"));
            glGetIntegerv(0x8C90,&bx);
            glGetIntegerv(0x8C91,&by);
            if(bx<1 || by<1 || glGetError()!=GL_NO_ERROR)motion=nullptr;
        }
        if(!motion){bx=by=8;scale=4;}
        luma=program(gray);
        blend=program(warp);
        probe=program(discontinuity);
        glGenTextures(1,&grid);
        glBindTexture(GL_TEXTURE_2D,grid);
        glTexStorage2D(GL_TEXTURE_2D,1,GL_RGBA8,cols,rows);
        glGenFramebuffers(1,&fbo);
        return luma && blend && probe && fbo;
    }
    ~Interpolator(){
        glDeleteFramebuffers(1,&fbo);
        glDeleteTextures(4,tex);
        glDeleteTextures(1,&grid);
        glDeleteProgram(probe);
        glDeleteProgram(luma);
        glDeleteProgram(blend);
        glDeleteProgram(search);
    }
    void resize(int width,int height) {
        int x=((width+scale*bx-1)/(scale*bx))*bx, y=((height+scale*by-1)/(scale*by))*by;
        if(w==x && h==y)return;
        w=x;h=y;lastB=-1;
        glDeleteTextures(4,tex);
        glGenTextures(4,tex);
        for(int i=0;i<4;i++){
            glBindTexture(GL_TEXTURE_2D,tex[i]);
            glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MIN_FILTER,GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_MAG_FILTER,GL_LINEAR);
            glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_S,GL_CLAMP_TO_EDGE);
            glTexParameteri(GL_TEXTURE_2D,GL_TEXTURE_WRAP_T,GL_CLAMP_TO_EDGE);
            if(i<2)glTexStorage2D(GL_TEXTURE_2D,1,GL_R8,w,h);
            else glTexStorage2D(GL_TEXTURE_2D,1,motion?GL_RGBA16F:GL_RGBA8,w/bx,h/by);
        }
    }
    void draw(GLuint p,GLuint target,int width,int height,std::initializer_list<GLuint> inputs){
        if(target)glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,target,0);
        glViewport(0,0,width,height);
        glUseProgram(p);
        int i=0;
        for(auto t:inputs){
            glActiveTexture(GL_TEXTURE0+i++);
            glBindTexture(GL_TEXTURE_2D,t);
        }
        glDrawArrays(GL_TRIANGLES,0,3);
    }
    void flowUniforms(GLuint p) const {
        glUseProgram(p);
        glUniform2f(glGetUniformLocation(p,"pixel"),1.f/w,1.f/h);
        glUniform2f(glGetUniformLocation(p,"decode"),motion?1.f:255.f,motion?0.f:-128.f);
    }
    bool detectCut(const MbVideoFrame &f) {
        flowUniforms(probe);
        draw(probe,grid,cols,rows,{f.previous_texture,f.current_texture,tex[2],tex[3]});
        constexpr int count=cols*rows;
        unsigned char samples[count][4]{};
        glReadPixels(0,0,cols,rows,GL_RGBA,GL_UNSIGNED_BYTE,samples);
        int raw=0, residual=0, changed=0;
        for(const auto &cell:samples) {
            raw+=cell[0];
            residual+=cell[1];
            changed+=cell[1]>26;
        }
        // A new subtitle or a foreground object alone must not stop the pair.
        return raw>34*count && residual>25*count && changed*3>count;
    }
    int run(const MbVideoFrame &f){
        int64_t start=now();
        if(!f.previous_texture || f.current_us<=f.previous_us || start>=f.deadline_ns)return MBV_SKIP;
        if(epoch!=f.epoch){lastB=-1;epoch=f.epoch;missed=f.missed;good=slow=0;}
        resize(f.width,f.height);
        if(lastB!=f.current_us || lastA!=f.previous_us){
            glBindFramebuffer(GL_FRAMEBUFFER,fbo);
            if(lastB==f.previous_us)std::swap(tex[0],tex[1]);
            else draw(luma,tex[0],w,h,{f.previous_texture});
            draw(luma,tex[1],w,h,{f.current_texture});
            if(motion){
                motion(tex[0],tex[1],tex[2]);
                motion(tex[1],tex[0],tex[3]);
                if(glGetError()!=GL_NO_ERROR){
                    motion=nullptr;scale=4;w=0;bx=by=8;
                    return MBV_SKIP;
                }
            }else{
                if(!search)search=program(match);
                if(!search)return MBV_UNSUPPORTED;
                draw(search,tex[2],w/bx,h/by,{tex[0],tex[1]});
                draw(search,tex[3],w/bx,h/by,{tex[1],tex[0]});
            }
            lastA=f.previous_us;
            lastB=f.current_us;
            cut=detectCut(f);
        }
        glBindFramebuffer(GL_FRAMEBUFFER,f.output_fbo);
        // Leave the original frame in the timeline until its real successor is due.
        if(cut)return MBV_SKIP;
        flowUniforms(blend);
        glUniform1f(glGetUniformLocation(blend,"phase"),float(f.target_us-lastA)/float(lastB-lastA));
        draw(blend,0,f.width,f.height,{f.previous_texture,f.current_texture,tex[2],tex[3]});
        glFinish();
        int64_t end=now();
        if(end>=f.deadline_ns || f.missed>missed || end-start>15500000){
            good=0;
            if(++slow>=3){
                scale=std::min(4,scale*2);
                *f.next_fps=60;slow=0;
            }
        }else{
            slow=0;
            if(end-start<5800000 && ++good>90){
                if(f.display_hz>=90)*f.next_fps=uint32_t(std::min(120.f,f.display_hz)+.5f);
                else if(motion)scale=std::max(1,scale/2);
                good=0;
            }
        }
        if(f.size>=sizeof(MbVideoFrame) && f.detail && f.detail_capacity)
            std::snprintf(f.detail,f.detail_capacity,"%s %d×%d",motion?"QCOM ME":"GLES",w,h);
        missed=f.missed;
        return end<f.deadline_ns?MBV_OK:MBV_NOT_READY;
    }
};
void *create(const char *,const char *){
    auto p=std::make_unique<Interpolator>();
    return p->init()?p.release():nullptr;
}
void destroy(void *p){delete static_cast<Interpolator*>(p);}
int32_t process(void *p,const MbVideoFrame *f){return static_cast<Interpolator*>(p)->run(*f);}
const MbVideoV2 api{2,sizeof(MbVideoV2),create,destroy,process};
}
MBX_EXPORT_TABLE("video.frames",api)
