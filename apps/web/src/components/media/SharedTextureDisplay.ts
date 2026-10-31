// Electron 44 Linux shared images advertise GLES/Raster usage. Keep their
// presentation on that GPU path; no media encoder or CPU pixel readback.
export class SharedTextureDisplay {
  private readonly gl: WebGL2RenderingContext
  private readonly program: WebGLProgram
  private readonly texture: WebGLTexture
  private closed = false
  private verifiedFormat = ''
  constructor(private readonly canvas: HTMLCanvasElement) {
    const gl = canvas.getContext('webgl2', { alpha: false, antialias: false, depth: false, stencil: false, preserveDrawingBuffer: false })
    if (!gl) throw new Error('GPU_VIDEO_DISPLAY_UNAVAILABLE')
    this.gl = gl
    const shader = (type: number, text: string) => {
      const shader = gl.createShader(type)!
      gl.shaderSource(shader, text); gl.compileShader(shader)
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) { const error = gl.getShaderInfoLog(shader); gl.deleteShader(shader); throw new Error(error ?? 'VIDEO_SHADER_FAILED') }
      return shader
    }
    const vertex = shader(gl.VERTEX_SHADER, '#version 300 es\nout vec2 uv; void main(){vec2 p=vec2((gl_VertexID==1)?3.0:-1.0,(gl_VertexID==2)?3.0:-1.0);gl_Position=vec4(p,0,1);uv=vec2((p.x+1.0)*.5,(1.0-p.y)*.5);}')
    const fragment = shader(gl.FRAGMENT_SHADER, '#version 300 es\nprecision highp float; in vec2 uv; uniform sampler2D image; out vec4 pixel; void main(){pixel=texture(image,uv);}')
    const program = gl.createProgram()!
    gl.attachShader(program, vertex); gl.attachShader(program, fragment); gl.linkProgram(program); gl.deleteShader(vertex); gl.deleteShader(fragment)
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program) ?? 'VIDEO_PROGRAM_FAILED')
    this.program = program; this.texture = gl.createTexture()!
    gl.useProgram(program); gl.bindTexture(gl.TEXTURE_2D, this.texture)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR)
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE); gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE)
    gl.clearColor(0, 0, 0, 1)
  }
  async render(frame: VideoFrame, hdr: boolean) {
    if (this.closed) return
    if (hdr) throw new Error('HDR_DISPLAY_UNSUPPORTED: this Electron Linux compositor cannot preserve extended luminance')
    const gl = this.gl
    if (gl.isContextLost()) throw new Error('GPU_VIDEO_CONTEXT_LOST')
    const width = Math.max(1, Math.round(this.canvas.clientWidth * devicePixelRatio)), height = Math.max(1, Math.round(this.canvas.clientHeight * devicePixelRatio))
    if (this.canvas.width !== width || this.canvas.height !== height) { this.canvas.width = width; this.canvas.height = height }
    gl.viewport(0, 0, width, height); gl.clear(gl.COLOR_BUFFER_BIT)
    gl.bindTexture(gl.TEXTURE_2D, this.texture); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, frame)
    const format = `${frame.format}/${frame.codedWidth}/${frame.codedHeight}`
    if (format !== this.verifiedFormat) { const error = gl.getError(); if (error !== gl.NO_ERROR) throw new Error(`GPU_VIDEO_IMPORT_FAILED:${error}`); this.verifiedFormat = format }
    const scale = Math.min(width / frame.displayWidth, height / frame.displayHeight), drawWidth = Math.round(frame.displayWidth * scale), drawHeight = Math.round(frame.displayHeight * scale)
    gl.viewport(Math.round((width - drawWidth) / 2), Math.round((height - drawHeight) / 2), drawWidth, drawHeight)
    gl.useProgram(this.program); gl.drawArrays(gl.TRIANGLES, 0, 3); gl.flush()
  }
  close() { this.closed = true; this.gl.deleteTexture(this.texture); this.gl.deleteProgram(this.program) }
}
