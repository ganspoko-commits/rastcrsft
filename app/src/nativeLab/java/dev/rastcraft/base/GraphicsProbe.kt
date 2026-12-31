package dev.rastcraft.base

import android.opengl.EGL14.*
import android.opengl.EGLConfig
import android.opengl.GLES20

/** Called in :game, before Godot owns the EGL display. Never override an unknown driver. */
internal object GraphicsProbe {
    fun driver():String = runCatching { readRenderer() }.getOrDefault("")

    private fun readRenderer():String {
        if(eglGetCurrentContext()!=EGL_NO_CONTEXT)return ""
        val display=eglGetDisplay(EGL_DEFAULT_DISPLAY)
        if(display==EGL_NO_DISPLAY || !eglInitialize(display,null,0,null,0))return ""
        var surface=EGL_NO_SURFACE
        var context=EGL_NO_CONTEXT
        try {
            val attributes=intArrayOf(EGL_SURFACE_TYPE,EGL_PBUFFER_BIT,
                EGL_RENDERABLE_TYPE,EGL_OPENGL_ES2_BIT,EGL_NONE)
            val configs=arrayOfNulls<EGLConfig>(1)
            if(!eglChooseConfig(display,attributes,0,configs,0,1,IntArray(1),0))return ""
            val cfg=configs[0] ?: return ""
            context=eglCreateContext(display,cfg,EGL_NO_CONTEXT,
                intArrayOf(EGL_CONTEXT_CLIENT_VERSION,3,EGL_NONE),0)
            if(context==EGL_NO_CONTEXT)return ""
            surface=eglCreatePbufferSurface(display,cfg,intArrayOf(EGL_WIDTH,1,EGL_HEIGHT,1,EGL_NONE),0)
            if(surface==EGL_NO_SURFACE || !eglMakeCurrent(display,surface,surface,context))return ""
            return GLES20.glGetString(GLES20.GL_RENDERER).orEmpty()
        } finally {
            eglMakeCurrent(display,EGL_NO_SURFACE,EGL_NO_SURFACE,EGL_NO_CONTEXT)
            if(surface!=EGL_NO_SURFACE)eglDestroySurface(display,surface)
            if(context!=EGL_NO_CONTEXT)eglDestroyContext(display,context)
            eglTerminate(display)
        }
    }
}
