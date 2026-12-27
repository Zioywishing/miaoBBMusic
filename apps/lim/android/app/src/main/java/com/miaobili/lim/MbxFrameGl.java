package com.miaobili.lim;

import android.graphics.SurfaceTexture;
import android.hardware.HardwareBuffer;
import android.opengl.EGLConfig;
import android.opengl.EGLContext;
import android.opengl.EGLDisplay;
import android.opengl.EGLSurface;
import android.util.Size;
import android.view.Surface;
import java.util.ArrayList;
import static android.opengl.EGL14.*;
import static android.opengl.GLES30.*;
import static android.opengl.GLES11Ext.GL_TEXTURE_EXTERNAL_OES;

/** A private GL thread owns the codec texture, shared slots, and display producer. */
final class MbxFrameGl {
    private static final int MAX_SLOTS = 9;
    private static native boolean bindImage(HardwareBuffer buffer,int texture,int width,int height);
    private static final long USAGE = HardwareBuffer.USAGE_GPU_SAMPLED_IMAGE | HardwareBuffer.USAGE_GPU_COLOR_OUTPUT;
    private static final String VS = "#version 300 es\nuniform mat4 m; out highp vec2 uv;" +
            "void main(){vec2 p=vec2((gl_VertexID<<1)&2,gl_VertexID&2);" +
            "uv=(m*vec4(p,0,1)).xy;gl_Position=vec4(2.*p-1.,0,1);}";
    private static final String FS = "precision highp float; in vec2 uv; out vec4 c;" +
            "void main(){c=vec4(texture(img,uv).rgb,1.);}";
    private static final float[] ID = {1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1};
    private final float[] matrix = new float[16];
    private final int[] tmp = new int[1];
    private final ArrayList<Slot> pool = new ArrayList<>();
    private EGLDisplay display = EGL_NO_DISPLAY;
    private EGLContext context = EGL_NO_CONTEXT;
    private EGLSurface window = EGL_NO_SURFACE, pbuffer = EGL_NO_SURFACE;
    private EGLConfig config;
    private int width,height,external,copy,blit,fbo;
    private Size windowSize;
    SurfaceTexture decoder;
    Surface input;

    static final class Slot {
        final int texture;
        final HardwareBuffer buffer;
        private int refs;
        private boolean retired;
        private long readFence;
        Slot(int texture, HardwareBuffer buffer) { this.texture=texture; this.buffer=buffer; }
        synchronized boolean free() {
            if (refs!=0 || retired) return false;
            if (readFence!=0) {
                int state=glClientWaitSync(readFence,0,0);
                if(state==GL_TIMEOUT_EXPIRED)return false;
                check(state!=GL_WAIT_FAILED,"display fence");
                glDeleteSync(readFence);
                readFence=0;
            }
            return true;
        }
        synchronized Slot retain() { ++refs; return this; }
        synchronized void drop() {
            if (--refs==0 && retired) buffer.close();
        }
        synchronized void retire() {
            retired=true;
            if (refs==0) buffer.close();
        }
    }

    private static void check(boolean ok, String where) {
        if (!ok) throw new IllegalStateException(where+" EGL "+Integer.toHexString(eglGetError())
                +" GL "+Integer.toHexString(glGetError()));
    }

    private int shader(int kind,String src) {
        int s=glCreateShader(kind);
        glShaderSource(s,src);
        glCompileShader(s);
        glGetShaderiv(s,GL_COMPILE_STATUS,tmp,0);
        if(tmp[0]==0) throw new IllegalStateException(glGetShaderInfoLog(s));
        return s;
    }
    private int program(String uniforms) {
        int vs=shader(GL_VERTEX_SHADER,VS), fs=shader(GL_FRAGMENT_SHADER,"#version 300 es\n"+uniforms+FS);
        int p=glCreateProgram();
        glAttachShader(p,vs); glAttachShader(p,fs); glLinkProgram(p);
        glDeleteShader(vs); glDeleteShader(fs);
        glGetProgramiv(p,GL_LINK_STATUS,tmp,0);
        check(tmp[0]==1,"link");
        return p;
    }

    void open(int w,int h) {
        System.loadLibrary("mbxvideo");
        width=w; height=h;
        display=eglGetDisplay(EGL_DEFAULT_DISPLAY);
        check(eglInitialize(display,null,0,null,0),"display");
        EGLConfig[] configs=new EGLConfig[1];
        int[] attrs={EGL_RENDERABLE_TYPE,0x40,EGL_SURFACE_TYPE,EGL_PBUFFER_BIT|EGL_WINDOW_BIT,
                EGL_RED_SIZE,8,EGL_GREEN_SIZE,8,EGL_BLUE_SIZE,8,EGL_ALPHA_SIZE,8,EGL_NONE};
        check(eglChooseConfig(display,attrs,0,configs,0,1,tmp,0)&&tmp[0]>0,"config");
        config=configs[0];
        context=eglCreateContext(display,config,EGL_NO_CONTEXT,new int[]{EGL_CONTEXT_CLIENT_VERSION,3,EGL_NONE},0);
        pbuffer=eglCreatePbufferSurface(display,config,new int[]{EGL_WIDTH,1,EGL_HEIGHT,1,EGL_NONE},0);
        check(eglMakeCurrent(display,pbuffer,pbuffer,context),"context");
        copy=program("#extension GL_OES_EGL_image_external_essl3 : require\nuniform highp samplerExternalOES img;");
        blit=program("uniform highp sampler2D img;");
        glGenFramebuffers(1,tmp,0);
        fbo=tmp[0];
        glGenTextures(1,tmp,0);
        external=tmp[0];
        glBindTexture(GL_TEXTURE_EXTERNAL_OES,external);
        glTexParameteri(GL_TEXTURE_EXTERNAL_OES,GL_TEXTURE_MIN_FILTER,GL_LINEAR);
        glTexParameteri(GL_TEXTURE_EXTERNAL_OES,GL_TEXTURE_MAG_FILTER,GL_LINEAR);
        decoder=new SurfaceTexture(external);
        decoder.setDefaultBufferSize(w,h);
        input=new Surface(decoder);
        // Reject unsupported imports before switching the decoder.
        for(int i=0;i<3;i++) allocate();
    }
    private Slot allocate() {
        HardwareBuffer buffer=HardwareBuffer.create(width,height,HardwareBuffer.RGBA_8888,1,USAGE);
        glGenTextures(1,tmp,0);
        Slot slot=new Slot(tmp[0],buffer);
        pool.add(slot);
        check(bindImage(buffer,slot.texture,width,height),"import");
        return slot;
    }
    // Keep room for a decoder delivery even when several interpolants are
    // ready ahead of the clock. A pending display fence still occupies a slot.
    Slot take(boolean original) {
        int available=MAX_SLOTS-pool.size();
        Slot first=null;
        for(Slot slot:pool) if(slot.free()) {
            if(first==null)first=slot;
            if(++available>(original?0:1))break;
        }
        if(available<=(original?0:1))return null;
        return (first==null ? allocate() : first).retain();
    }

    void attach(Surface surface) {
        window=eglCreateWindowSurface(display,config,surface,new int[]{EGL_NONE},0);
        check(window!=EGL_NO_SURFACE && eglMakeCurrent(display,window,window,context),"output");
        eglSwapInterval(display,0);
    }
    private void draw(int p,int type,int texture,float[] m,int w,int h) {
        glViewport(0,0,w,h);
        glUseProgram(p);
        glUniformMatrix4fv(glGetUniformLocation(p,"m"),1,false,m,0);
        glBindTexture(type,texture);
        glDrawArrays(GL_TRIANGLES,0,3);
        check(glGetError()==GL_NO_ERROR,"draw");
    }
    void capture(Slot slot) {
        decoder.updateTexImage();
        decoder.getTransformMatrix(matrix);
        glBindFramebuffer(GL_FRAMEBUFFER,fbo);
        glFramebufferTexture2D(GL_FRAMEBUFFER,GL_COLOR_ATTACHMENT0,GL_TEXTURE_2D,slot.texture,0);
        check(glCheckFramebufferStatus(GL_FRAMEBUFFER)==GL_FRAMEBUFFER_COMPLETE,"capture");
        draw(copy,GL_TEXTURE_EXTERNAL_OES,external,matrix,width,height);
        // Publish only completed writes. The codec and audio threads never wait here.
        glFinish();
    }
    Size show(Slot slot) {
        glBindFramebuffer(GL_FRAMEBUFFER,0);
        check(eglQuerySurface(display,window,EGL_WIDTH,tmp,0),"width");
        int w=tmp[0];
        check(eglQuerySurface(display,window,EGL_HEIGHT,tmp,0),"height");
        int h=tmp[0];
        draw(blit,GL_TEXTURE_2D,slot.texture,ID,w,h);
        check(eglSwapBuffers(display,window),"swap");
        // A worker may reuse this allocation only after all texture reads finish.
        slot.readFence=glFenceSync(GL_SYNC_GPU_COMMANDS_COMPLETE,0);
        if(slot.readFence==0)glFinish();
        else glFlush();
        if(windowSize==null || windowSize.getWidth()!=w || windowSize.getHeight()!=h)
            windowSize=new Size(w,h);
        return windowSize;
    }

    void close() {
        if(input!=null) input.release();
        if(decoder!=null) decoder.release();
        if(display!=EGL_NO_DISPLAY) {
            eglMakeCurrent(display,EGL_NO_SURFACE,EGL_NO_SURFACE,EGL_NO_CONTEXT);
            if(window!=EGL_NO_SURFACE) eglDestroySurface(display,window);
            if(pbuffer!=EGL_NO_SURFACE) eglDestroySurface(display,pbuffer);
            if(context!=EGL_NO_CONTEXT) eglDestroyContext(display,context);
            eglTerminate(display);
        }
        for(Slot slot:pool)slot.retire();
    }
}
