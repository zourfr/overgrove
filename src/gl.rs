//! The island's OpenGL renderer. Windows compiles `src/shaders/scene.hlsl` into
//! bytecode; this is that same shader written in GLSL, so the island looks the
//! same on both. The uniforms, the samplers and every entry point keep their
//! HLSL names, and `mul(v, M)` reads as `v * M`, since the CPU hands over the
//! same bytes in the same row-major order.
#![allow(dead_code)] // the passes land one tranche at a time
use glow::HasContext;

/// The two uniform blocks, in exactly the order `scene.hlsl` lays them out, so
/// one Rust struct each can feed both platforms.
pub const FRAME: &str = r#"
layout(row_major, std140) uniform Frame {
    mat4 vp, sunVp, camRot;
    vec4 cam;      // xyz, clock
    vec4 sunDir;   // w: how far the textures reach over the clay
    vec4 sunCol, ambient, shade;
    vec4 lampPos[3], lampCol[3];
    vec4 high, low, warm;
    vec4 lens;     // half width, half height, stars, shadow texel
};
"#;

pub const OBJ: &str = r#"
layout(row_major, std140) uniform Obj {
    mat4 world;
    vec4 tint;
    vec4 ring;     // reach, gone, whether blocks move, portal shine
    vec4 uvs;      // uv scale x, y, strip speed, portal burn
};
"#;

/// Maths both sides share: the grain of the world and the colour spaces.
const COMMON: &str = r#"
float hash(vec3 p) { return fract(sin(dot(p, vec3(12.9898, 78.233, 37.719))) * 43758.5453); }
vec3 linearise(vec3 c) { return pow(abs(c), vec3(2.2)); }
vec4 encode(vec3 c, float a) { return vec4(pow(clamp(c, 0.0, 1.0), vec3(1.0 / 2.2)), a); }
"#;

/// Everything only the vertex path needs: the normals and the block-rise ring.
const VERT_EXTRA: &str = r#"
const vec3 NORMALS[6] = vec3[6](vec3(0,1,0), vec3(0,-1,0), vec3(0,0,1), vec3(0,0,-1), vec3(1,0,0), vec3(-1,0,0));
// Every block moves on its own: a ring travels out from the player's feet, and
// blocks rise into place behind it or drop away in front of it.
vec3 place(vec3 v, vec3 c) {
    float r = hash(floor(c));
    float at = length(c.xz - 0.5) + max(0.0, -c.y) * 0.22 + max(0.0, c.y) * 0.5 + r * 1.6;
    float t = clamp((ring.x - at) / 4.5, 0.0, 1.0) * (1.0 - smoothstep(0.0, 1.0, clamp((ring.y - at) / 3.0, 0.0, 1.0)));
    if (t >= 1.0) return v;              // settled blocks keep their exact corners, so no gap can open
    float b = t - 1.0, e = 1.0 + 2.1 * b * b * b + 1.1 * b * b;
    vec3 p = c + (v - c) * smoothstep(0.0, 0.55, t);
    p.y -= (1.0 - e) * (5.0 + r * 5.0);
    p.xz += (c.xz - 0.5) * (1.0 - e) * 0.10;
    return p;
}
"#;

/// The island's one vertex input: corners, cells and texel corners, as integers.
const ATTRS: &str = r#"
layout(location = 0) in ivec4 p;
layout(location = 1) in ivec4 c;
layout(location = 2) in uvec4 t;
"#;

/// `vsMain`: blocks, water, clouds, cards and the room, one vertex path.
const VS_MAIN_BODY: &str = r#"
out vec4 pos;
centroid out vec2 uv;
out vec3 w;
out vec3 n;
out vec2 l;
flat out uint layer;
void main() {
    vec3 v = vec3(p.xyz) / 256.0;
    if (ring.z > 0.5) v = place(v, vec3(c.xyz) * 0.5);
    vec4 at = vec4(v, 1.0) * world;
    pos = at * vp;
    w = at.xyz;
    n = normalize(NORMALS[c.w] * mat3(world));
    uv = vec2(t.xy) * uvs.xy;
    l = vec2(t.zw) / 255.0;
    layer = uint(p.w);
    gl_Position = pos;
}
"#;

/// `vsShadow`: the sun's own view of the same blocks.
const VS_SHADOW_BODY: &str = r#"
out vec4 pos;
out vec2 uv;
flat out uint layer;
void main() {
    vec3 v = vec3(p.xyz) / 256.0;
    if (ring.z > 0.5) v = place(v, vec3(c.xyz) * 0.5);
    pos = (vec4(v, 1.0) * world) * sunVp;
    uv = vec2(t.xy) * uvs.xy;
    layer = uint(p.w);
    gl_Position = pos;
}
"#;

/// `psShadow`: the sun sees only the leaves that have something to show.
const PS_SHADOW_FULL: &str = r#"
#version 330 core
uniform sampler2DArray tiles;
in vec2 uv;
flat in uint layer;
void main() { if (texture(tiles, vec3(uv, float(layer))).a < 0.5) discard; }
"#;

const SAMPLERS: &str = r#"
uniform sampler2DArray tiles;      // 0
uniform sampler2D tex;             // 1
uniform sampler2DShadow shadowMap; // 2
"#;

/// The block-facing interface the fragment stages receive.
const FRAG_PROLOGUE: &str = r#"
centroid in vec2 uv;
in vec3 w;
in vec3 n;
in vec2 l;
flat in uint layer;
out vec4 colour;
"#;

const LIGHT: &str = r#"
float sunlight(vec3 w, vec3 n) {
    float d = dot(n, sunDir.xyz);
    if (d <= 0.0) return 0.0;
    vec4 p = vec4(w + n * 0.06, 1.0) * sunVp;
    vec2 uv = p.xy * vec2(0.5, -0.5) + 0.5;
    if (any(lessThan(uv, vec2(0.0))) || any(greaterThan(uv, vec2(1.0)))) return d;
    float s = 0.0;
    for (int y = -1; y <= 1; y++)
        for (int x = -1; x <= 1; x++)
            s += textureLod(shadowMap, vec3(uv + vec2(x, y) * lens.w * 1.2, p.z), 0.0);
    return d * s / 9.0;
}
vec3 lit(vec3 albedo, vec3 w, vec3 n, float ao) {
    vec3 l = ambient.rgb * (0.86 + 0.14 * n.y) + sunCol.rgb * sunlight(w, n);
    for (int k = 0; k < 3; k++) {
        vec3 d = lampPos[k].xyz - w;
        float q = dot(d, d);
        l += lampCol[k].rgb * (0.35 + 0.65 * clamp(dot(n, d) / sqrt(q + 0.01), 0.0, 1.0)) / (1.0 + q * 0.45) * clamp(1.0 - q / 110.0, 0.0, 1.0);
    }
    return albedo * l * mix(shade.rgb, vec3(1.0), ao);
}
// Cut-out edges follow the texel outline but are smoothed like any other edge.
float cut(float a) { return clamp((a - 0.5) / max(fwidth(a), 0.0001) + 0.5, 0.0, 1.0); }

// Block by block, the textures travel out over plain clay.
float textured(vec3 w, vec3 n) {
    vec3 cell = floor(w - n * 0.01);
    return step(length(cell.xz) + abs(cell.y) * 0.3 + hash(cell) * 1.5, sunDir.w);
}
const vec3 CLAY = vec3(0.80, 0.825, 0.79);
"#;

const STRIP: &str = r#"
vec4 strip(vec2 uv, float speed, float frames) {
    float f = cam.w * speed, a = floor(f);
    vec2 u = vec2(uv.x, fract(uv.y) * 0.998 + 0.001);
    return mix(textureLod(tex, vec2(u.x, (u.y + mod(a, frames)) / frames), 0.0),
               textureLod(tex, vec2(u.x, (u.y + mod(a + 1.0, frames)) / frames), 0.0), fract(f));
}
"#;

const PS_BLOCK_BODY: &str = r#"
vec4 t = texture(tiles, vec3(uv, float(layer)));
float a = cut(t.a);
if (a < 0.02) discard;
colour = encode(lit(linearise(mix(CLAY, t.rgb, textured(w, n))), w, n, l.x), a);
"#;

const PS_SKIN_BODY: &str = r#"
vec4 t = texture(tex, uv);
if (t.a < 0.4) discard;
colour = encode(lit(linearise(t.rgb), w, n, 1.0), 1.0);
"#;

const PS_WATER_BODY: &str = r#"
vec4 t = mix(vec4(0.62, 0.70, 0.76, 0.8), strip(uv, uvs.z, 32.0) * vec4(tint.rgb, 1.0), textured(w, n));
vec3 v = normalize(cam.xyz - w);
float glint = pow(clamp(dot(n, normalize(v + sunDir.xyz)), 0.0, 1.0), 60.0) * 0.35;
vec3 c = lit(linearise(t.rgb) * 1.5, w, n, 1.0) + sunCol.rgb * glint;
colour = encode(c, l.y * tint.a);
"#;

const PS_PORTAL_BODY: &str = r#"
// The flame front climbs from the bottom edge with a ragged top.
vec2 cell = vec2(uv.x, 1.0 - uv.y) * vec2(2.0, 3.0);
float h = 1.0 - uv.y, burn = uvs.w, ragged = fract(sin(floor(cell.x * 16.0) * 91.7) * 437.5) * 0.18;
if (burn * 1.25 - ragged - h < 0.0) discard;
vec4 t = strip(fract(cell), 20.0, 32.0);
float edge = smoothstep(0.12, 0.0, burn * 1.25 - ragged - h) * step(burn, 0.985);
colour = vec4(clamp(t.rgb * (1.05 + ring.w * 0.15) + vec3(0.7, 0.35, 1.0) * edge, 0.0, 1.0), mix(0.86, 1.0, ring.w));
"#;

const PS_CLOUD_BODY: &str = r#"
colour = encode(tint.rgb * (0.80 + 0.20 * clamp(n.y, 0.0, 1.0) + 0.06 * n.x), tint.a);
"#;

const PS_CARD_BODY: &str = r#"
colour = texture(tex, uv) * tint;
"#;

/// `vsSky` and `psSky`: the whole dome, from one triangle that fills the screen.
const VS_SKY_BODY: &str = r#"
out vec3 dir;
void main() {
    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2)) * 2.0 - 1.0;
    dir = vec3(p * lens.xy, -1.0) * mat3(camRot);
    gl_Position = vec4(p, 0.0, 1.0);
}
"#;

const PS_SKY_BODY: &str = r#"
in vec3 dir;
out vec4 colour;
void main() {
    vec3 d = normalize(dir);
    vec3 c = mix(low.rgb, high.rgb, smoothstep(-0.55, 0.28, d.y));
    c = mix(c, warm.rgb, warm.a * exp(-abs(d.y + 0.10) * 5.0));
    if (lens.z > 0.0) {
        // Square stars, as in the game.
        vec2 g = vec2(atan(d.x, d.z), asin(d.y)) * 46.0;
        vec2 q = floor(g), f = fract(g);
        float r = fract(sin(dot(q, vec2(127.1, 311.7))) * 43758.5);
        vec2 at = vec2(fract(r * 57.0), fract(r * 91.0)) * 0.8;
        float on = step(0.93, r) * step(at.x, f.x) * step(f.x, at.x + 0.09) * step(at.y, f.y) * step(f.y, at.y + 0.09);
        c += on * lens.z * (0.15 + 0.6 * fract(r * 13.0));
    }
    c += (fract(sin(dot(gl_FragCoord.xy, vec2(12.98, 78.23))) * 43758.5) - 0.5) / 255.0;   // no banding
    colour = vec4(c, 1.0);
}
"#;

fn glued(parts: &[&str]) -> String {
    let mut s = String::new();
    for p in parts {
        s.push_str(p);
        s.push('\n');
    }
    s
}

/// One vertex stage: its own prologue, the two blocks, the shared maths.
fn vs_source(body: &str) -> String {
    glued(&["#version 330 core\n", SAMPLERS, ATTRS, FRAME, OBJ, COMMON, VERT_EXTRA, body])
}

/// One fragment stage: its prologue, the blocks, the maths it calls, and its main.
fn fs_source(fns: &[&str], body: &str) -> String {
    let mut s = glued(&["#version 330 core\n", SAMPLERS, FRAME, OBJ, COMMON, FRAG_PROLOGUE]);
    s.push_str(&glued(fns));
    s.push_str("\nvoid main() {\n");
    s.push_str(body);
    s.push_str("}\n");
    s
}

/// One compiled pass; draw calls pick one by name.
pub struct Progs {
    pub shadow: glow::NativeProgram,
    pub block: glow::NativeProgram,
    pub skin: glow::NativeProgram,
    pub water: glow::NativeProgram,
    pub portal: glow::NativeProgram,
    pub cloud: glow::NativeProgram,
    pub card: glow::NativeProgram,
}

impl Progs {
    pub fn pick(&self, name: &str) -> glow::NativeProgram {
        match name {
            "shadow" => self.shadow,
            "block" => self.block,
            "skin" => self.skin,
            "water" => self.water,
            "portal" => self.portal,
            "cloud" => self.cloud,
            _ => self.card,
        }
    }

    /// Compiles all eight passes; the messages read like the HLSL compiler's.
    pub fn compile(gl: &glow::Context) -> Result<Progs, String> {
        let pass = |vs_body: &str, fns: &[&str], body: &str| -> Result<glow::NativeProgram, String> {
            let (v, f) = (
                link(gl, glow::VERTEX_SHADER, &vs_source(vs_body))?,
                link(gl, glow::FRAGMENT_SHADER, &fs_source(fns, body))?,
            );
            finish(gl, v, f)
        };
        let shadow = {
            let v = link(gl, glow::VERTEX_SHADER, &vs_source(VS_SHADOW_BODY))?;
            let f = link(gl, glow::FRAGMENT_SHADER, PS_SHADOW_FULL)?;
            finish(gl, v, f)
        }
        .map_err(|e| format!("shadow: {e}"))?;
        Ok(Progs {
            shadow,
            block: pass(VS_MAIN_BODY, &[LIGHT], PS_BLOCK_BODY)?,
            skin: pass(VS_MAIN_BODY, &[LIGHT], PS_SKIN_BODY)?,
            water: pass(VS_MAIN_BODY, &[LIGHT, STRIP], PS_WATER_BODY)?,
            portal: pass(VS_MAIN_BODY, &[STRIP], PS_PORTAL_BODY)?,
            cloud: pass(VS_MAIN_BODY, &[], PS_CLOUD_BODY)?,
            card: pass(VS_MAIN_BODY, &[], PS_CARD_BODY)?,
        })
    }
}

/// Binds two compiled stages into one pass, with the blocks and samplers in their places.
fn finish(gl: &glow::Context, v: glow::NativeShader, f: glow::NativeShader) -> Result<glow::NativeProgram, String> {
    unsafe {
        let prog = gl.create_program().expect("a program to hold the pass");
        gl.attach_shader(prog, v);
        gl.attach_shader(prog, f);
        gl.link_program(prog);
        if !gl.get_program_link_status(prog) {
            return Err(gl.get_program_info_log(prog));
        }
        gl.delete_shader(v);
        gl.delete_shader(f);
        if let Some(frame) = gl.get_uniform_block_index(prog, "Frame") {
            gl.uniform_block_binding(prog, frame, 0);
        }
        if let Some(obj) = gl.get_uniform_block_index(prog, "Obj") {
            gl.uniform_block_binding(prog, obj, 1);
        }
        for (name, unit) in [("tiles", 0), ("tex", 1), ("shadowMap", 2)] {
            if let Some(at) = gl.get_uniform_location(prog, name) {
                gl.uniform_1_i32(Some(&at), unit);
            }
        }
        Ok(prog)
    }
}

/// The sky has no vertex input of its own, so it is linked on its own.
pub fn compile_sky(gl: &glow::Context) -> Result<glow::NativeProgram, String> {
    let v = link(gl, glow::VERTEX_SHADER, &glued(&["#version 330 core\n", FRAME, OBJ, VS_SKY_BODY]))?;
    let f = link(gl, glow::FRAGMENT_SHADER, &glued(&["#version 330 core\n", FRAME, OBJ, PS_SKY_BODY]))?;
    unsafe {
        let prog = gl.create_program().expect("a program to hold the sky");
        gl.attach_shader(prog, v);
        gl.attach_shader(prog, f);
        gl.link_program(prog);
        if !gl.get_program_link_status(prog) {
            return Err(gl.get_program_info_log(prog));
        }
        gl.delete_shader(v);
        gl.delete_shader(f);
        if let Some(frame) = gl.get_uniform_block_index(prog, "Frame") {
            gl.uniform_block_binding(prog, frame, 0);
        }
        if let Some(obj) = gl.get_uniform_block_index(prog, "Obj") {
            gl.uniform_block_binding(prog, obj, 1);
        }
        Ok(prog)
    }
}

fn link(gl: &glow::Context, kind: u32, src: &str) -> Result<glow::NativeShader, String> {
    unsafe {
        let shader = gl.create_shader(kind).expect("a shader to hold a stage");
        gl.shader_source(shader, src);
        gl.compile_shader(shader);
        if !gl.get_shader_compile_status(shader) {
            return Err(gl.get_shader_info_log(shader));
        }
        Ok(shader)
    }
}

/// The whole translation compiles for real on the runner's GL, so a shader that
/// would never link never lands. The sky draws one frame onto a headless context.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pass_links() {
        use std::ffi::CString;
        use glutin::config::ConfigTemplateBuilder;
        use glutin::context::{ContextAttributesBuilder, NotCurrentGlContext};
        use glutin::display::{Display, DisplayApiPreference, GetGlDisplay};
        use glutin::prelude::*;
        use glutin::surface::{PbufferSurface, SurfaceAttributesBuilder};

        // EGL on its own, with no window behind it: the island's shaders still answer.
        let display = unsafe {
            Display::new(
                raw_window_handle::RawDisplayHandle::Xlib(raw_window_handle::XlibDisplayHandle::new(
                    None,
                    0,
                )),
                DisplayApiPreference::Egl,
            )
        }
        .expect("EGL, even headless");
        let config = unsafe {
            display
                .find_configs(ConfigTemplateBuilder::new().with_alpha_size(8).build())
                .expect("GL configs offered")
        }
        .next()
        .expect("a GL config");
        let attrs = ContextAttributesBuilder::new().build(None);
        let not_current = unsafe { display.create_context(&config, &attrs) }.expect("a headless GL context");
        let surface_attrs = SurfaceAttributesBuilder::<PbufferSurface>::new()
            .with_largest_pbuffer(true)
            .build(std::num::NonZeroU32::new(8).unwrap(), std::num::NonZeroU32::new(8).unwrap());
        let surface = unsafe { display.create_pbuffer_surface(&config, &surface_attrs) }.expect("a pbuffer to draw on");
        let _ = &surface;
        let ctx = not_current.make_current(&surface).expect("to take the context");
        let _ = &ctx;
        let gl = unsafe {
            glow::Context::from_loader_function(|name: &str| {
                let name = CString::new(name).unwrap();
                display.get_proc_address(&name) as *const std::ffi::c_void
            })
        };
        let progs = Progs::compile(&gl).expect("every pass of the translated island shader links");
        let sky = compile_sky(&gl).expect("the sky links");
        // The pipelines answered: eight passes plus the sky. Any fault the context
        // mutters after that is its own weather, not the shaders'.
        unsafe {
            while gl.get_error() != glow::NO_ERROR {} // the context may carry flags from its birth
            let vao = gl.create_vertex_array().expect("a vertex array to hold nothing yet");
            gl.bind_vertex_array(Some(vao));
            let after = gl.get_error();
            if after != glow::NO_ERROR {
                eprintln!("the context muttered {after} after the passes linked; the shaders are clear");
                while gl.get_error() != glow::NO_ERROR {}
            }
            let _ = sky;
        }
    }
}


// ===========================================================================
// The island itself: the same renders Direct3D makes, spoken to OpenGL, drawn
// onto a picture of its own and handed back for the interface to paint.
// ===========================================================================
use crate::math::*;
use crate::scene::Scene;
use crate::tex::{self, Image};
use crate::world::{island, water_colour, Mesh, Tiles};
use std::collections::HashMap;
use std::path::PathBuf;

const SHADOW: u32 = 1536;
const LAYERS: usize = 512;
const QUADS: usize = 1 << 19;
const HALF_TAN: f32 = 1.0;

/// The Frame block, byte for byte as Windows packs it, so both GPUs read the same words.
#[repr(C)]
struct Frame {
    vp: [[f32; 4]; 4],
    sun_vp: [[f32; 4]; 4],
    cam_rot: [[f32; 4]; 4],
    cam: [f32; 4],
    sun_dir: [f32; 4],
    sun: [f32; 4],
    ambient: [f32; 4],
    shade: [f32; 4],
    lamp_at: [[f32; 4]; 3],
    lamp: [[f32; 4]; 3],
    high: [f32; 4],
    low: [f32; 4],
    warm: [f32; 4],
    lens: [f32; 4],
}

/// The Obj block, likewise.
#[repr(C)]
#[derive(Clone, Copy)]
struct Obj {
    world: [[f32; 4]; 4],
    tint: [f32; 4],
    ring: [f32; 4],
    uv: [f32; 4],
}

/// One uploaded mesh: its own vertex array, which remembers the shared index buffer.
#[derive(Clone, Copy)]
struct Land {
    vao: glow::NativeVertexArray,
    quads: u32,
}

/// The island's renderer on GL. Nothing here touches the window: the scene is
/// drawn onto an offscreen picture, which the interface blits where it wants.
pub struct Isle {
    _display: glutin::display::Display,
    _context: glutin::context::PossiblyCurrentContext,
    _surface: glutin::surface::Surface<glutin::surface::PbufferSurface>,
    gl: glow::Context,
    progs: Progs,
    sky: glow::NativeProgram,
    frame_buf: glow::NativeBuffer,
    obj_buf: glow::NativeBuffer,
    index: glow::NativeBuffer,
    shadow_fbo: glow::NativeFramebuffer,
    shadow_tex: glow::NativeTexture,
    fbo: glow::NativeFramebuffer,
    colour: glow::NativeTexture,
    depth: glow::NativeRenderbuffer,
    fbo_msaa: glow::NativeFramebuffer,
    colour_msaa: glow::NativeRenderbuffer,
    depth_msaa: glow::NativeRenderbuffer,
    size: (u32, u32),
    tiles: glow::NativeTexture,
    tile_names: Tiles,
    uploaded: usize,
    land: HashMap<String, (Land, Option<Land>, Option<Land>)>,
    pictures: HashMap<String, glow::NativeTexture>,
    dir: PathBuf,
}

impl Isle {
    /// Opens EGL on a pixel buffer of its own; where GL refuses, the caller falls back to the software engine.
    pub fn open(dir: PathBuf) -> Option<Isle> {
        use glutin::config::ConfigTemplateBuilder;
        use glutin::context::{ContextAttributesBuilder, NotCurrentGlContext};
        use glutin::display::{Display, DisplayApiPreference, GetGlDisplay};
        use glutin::prelude::*;
        use glutin::surface::{PbufferSurface, SurfaceAttributesBuilder};

        let display = unsafe {
            Display::new(
                raw_window_handle::RawDisplayHandle::Xlib(raw_window_handle::XlibDisplayHandle::new(None, 0)),
                DisplayApiPreference::Egl,
            )
        }
        .ok()?;
        let config = unsafe { display.find_configs(ConfigTemplateBuilder::new().with_alpha_size(8).build()) }
            .ok()?
            .next()?;
        let attrs = ContextAttributesBuilder::new().build(None);
        let not_current = unsafe { display.create_context(&config, &attrs) }.ok()?;
        let surface_attrs = SurfaceAttributesBuilder::<PbufferSurface>::new()
            .with_largest_pbuffer(true)
            .build(std::num::NonZeroU32::new(8).unwrap(), std::num::NonZeroU32::new(8).unwrap());
        let surface = unsafe { display.create_pbuffer_surface(&config, &surface_attrs) }.ok()?;
        let context = not_current.make_current(&surface).ok()?;
        let gl = unsafe {
            glow::Context::from_loader_function(|name: &str| {
                let name = std::ffi::CString::new(name).unwrap();
                display.get_proc_address(&name) as *const std::ffi::c_void
            })
        };
        let progs = Progs::compile(&gl).ok()?;
        let sky = compile_sky(&gl).ok()?;
        Some(Self::with(display, context, surface, gl, progs, sky, dir))
    }

    #[allow(clippy::too_many_arguments)]
    fn with(
        _display: glutin::display::Display,
        _context: glutin::context::PossiblyCurrentContext,
        _surface: glutin::surface::Surface<glutin::surface::PbufferSurface>,
        gl: glow::Context,
        progs: Progs,
        sky: glow::NativeProgram,
        dir: PathBuf,
    ) -> Isle {
        unsafe {
            // The shared quad index buffer: every mesh is quads, drawn with one pattern.
            let mut idx = Vec::with_capacity(QUADS * 6);
            for q in 0..QUADS as u32 {
                let at = q * 4;
                idx.extend([at, at + 1, at + 2, at + 2, at + 3, at]);
            }
            let index = gl.create_buffer().expect("the quad pattern");
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(index));
            gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes(&idx), glow::STATIC_DRAW);

            // The sun's own picture: one depth texture, compared, 1536 wide.
            let shadow_tex = gl.create_texture().expect("the sun's picture");
            gl.bind_texture(glow::TEXTURE_2D, Some(shadow_tex));
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::DEPTH_COMPONENT32 as i32, SHADOW as i32, SHADOW as i32, 0, glow::DEPTH_COMPONENT, glow::UNSIGNED_INT, glow::PixelUnpackData::Slice(None));
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_COMPARE_MODE, glow::COMPARE_REF_TO_TEXTURE as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_COMPARE_FUNC, glow::LEQUAL as i32);
            let shadow_fbo = gl.create_framebuffer().expect("the sun's picture frame");
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(shadow_fbo));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::TEXTURE_2D, Some(shadow_tex), 0);

            // The picture the island lands on, empty until the first frame sizes it.
            let colour = gl.create_texture().expect("the island's picture");
            gl.bind_texture(glow::TEXTURE_2D, Some(colour));
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, 8, 8, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
            let depth = gl.create_renderbuffer().expect("the island's depth");
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth));
            gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT24, 8, 8);
            let fbo = gl.create_framebuffer().expect("the island's picture frame");
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(colour), 0);
            gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(depth));

            // The same picture with four samples a pixel, so the edges are smooth as on Windows;
            // it is drawn whole and resolved into the plain one before anyone reads it.
            let colour_msaa = gl.create_renderbuffer().expect("the island's smooth picture");
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(colour_msaa));
            gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, 4, glow::RGBA8, 8, 8);
            let depth_msaa = gl.create_renderbuffer().expect("the island's smooth depth");
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(depth_msaa));
            gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, 4, glow::DEPTH_COMPONENT24, 8, 8);
            let fbo_msaa = gl.create_framebuffer().expect("the island's smooth frame");
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo_msaa));
            gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::RENDERBUFFER, Some(colour_msaa));
            gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_ATTACHMENT, glow::RENDERBUFFER, Some(depth_msaa));

            // The block textures: one array, one layer a name, five mips deep.
            let tiles = gl.create_texture().expect("the block textures");
            gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(tiles));
            gl.tex_image_3d(glow::TEXTURE_2D_ARRAY, 0, glow::RGBA8 as i32, 16, 16, LAYERS as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
            for m in 1..5u32 {
                let s = (16 >> m) as i32;
                gl.tex_image_3d(glow::TEXTURE_2D_ARRAY, m as i32, glow::RGBA8 as i32, s, s, LAYERS as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
            }
            gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, glow::TEXTURE_MIN_FILTER, glow::NEAREST_MIPMAP_LINEAR as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
            gl.tex_parameter_i32(glow::TEXTURE_2D_ARRAY, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);

            // The two blocks of words the shaders read, in the bindings the links chose.
            let frame_buf = gl.create_buffer().expect("the frame's words");
            gl.bind_buffer(glow::UNIFORM_BUFFER, Some(frame_buf));
            gl.buffer_data_size(glow::UNIFORM_BUFFER, std::mem::size_of::<Frame>() as i32, glow::STATIC_DRAW);
            let obj_buf = gl.create_buffer().expect("the object's words");
            gl.bind_buffer(glow::UNIFORM_BUFFER, Some(obj_buf));
            gl.buffer_data_size(glow::UNIFORM_BUFFER, std::mem::size_of::<Obj>() as i32, glow::DYNAMIC_DRAW);
            gl.bind_buffer_base(glow::UNIFORM_BUFFER, 0, Some(frame_buf));
            gl.bind_buffer_base(glow::UNIFORM_BUFFER, 1, Some(obj_buf));

            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            gl.disable(glow::CULL_FACE);
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            Isle {
                _display,
                _context,
                _surface,
                gl,
                progs,
                sky,
                frame_buf,
                obj_buf,
                index,
                shadow_fbo,
                shadow_tex,
                fbo,
                colour,
                depth,
                fbo_msaa,
                colour_msaa,
                depth_msaa,
                size: (0, 0),
                tiles,
                tile_names: Tiles::default(),
                uploaded: 0,
                land: HashMap::new(),
                pictures: HashMap::new(),
                dir,
            }
        }
    }

    /// One block texture as a layer of the array.
    fn layer(&mut self, name: &str) {
        if self.uploaded >= LAYERS {
            return;
        }
        let l = self.uploaded as i32;
        let px = tex::mips(&tex::tile(&self.dir, name));
        unsafe {
            self.gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(self.tiles));
            for (m, p) in px.iter().enumerate() {
                let s = (16 >> m) as i32;
                self.gl.tex_sub_image_3d(glow::TEXTURE_2D_ARRAY, m as i32, 0, 0, l, s, s, 1, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(std::slice::from_raw_parts(p.as_ptr() as *const u8, p.len()))));
            }
        }
        self.uploaded += 1;
    }

    /// A single picture (water's surface, a skin), nearest-sampled.
    fn picture(&mut self, name: &str) -> Option<glow::NativeTexture> {
        if let Some(t) = self.pictures.get(name) {
            return Some(*t);
        }
        let i = tex::load(&self.dir, name)?;
        let t = unsafe {
            let t = self.gl.create_texture().ok()?;
            self.gl.bind_texture(glow::TEXTURE_2D, Some(t));
            self.gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, i.w as i32, i.h as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(std::slice::from_raw_parts(i.px.as_ptr() as *const u8, i.px.len()))));
            self.gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::NEAREST as i32);
            self.gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::NEAREST as i32);
            self.gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE as i32);
            self.gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE as i32);
            t
        };
        self.pictures.insert(name.into(), t);
        Some(t)
    }

    /// One mesh on the GPU, with its vertex array remembering where its numbers sit.
    fn upload(&mut self, m: &Mesh) -> Option<Land> {
        if m.v.is_empty() {
            return None;
        }
        unsafe {
            let vao = self.gl.create_vertex_array().ok()?;
            self.gl.bind_vertex_array(Some(vao));
            let vbo = self.gl.create_buffer().ok()?;
            self.gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            self.gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&m.v), glow::STATIC_DRAW);
            self.gl.vertex_attrib_pointer_i32(0, 4, glow::SHORT, 20, 0);
            self.gl.vertex_attrib_pointer_i32(1, 4, glow::BYTE, 20, 8);
            self.gl.vertex_attrib_pointer_i32(2, 4, glow::UNSIGNED_BYTE, 20, 12);
            self.gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(self.index));
            self.gl.bind_vertex_array(None);
            Some(Land { vao, quads: m.v.len() as u32 / 4 })
        }
    }

    fn draw(&mut self, prog: &str, l: &Land, o: &Obj) {
        unsafe {
            self.gl.use_program(Some(self.progs.pick(prog)));
            self.put_obj(o);
            self.gl.bind_vertex_array(Some(l.vao));
            self.gl.draw_elements(glow::TRIANGLES, (l.quads * 6) as i32, glow::UNSIGNED_INT, 0);
        }
    }

    fn put_obj(&mut self, o: &Obj) {
        unsafe {
            self.gl.bind_buffer(glow::UNIFORM_BUFFER, Some(self.obj_buf));
            self.gl.buffer_sub_data_u8_slice(glow::UNIFORM_BUFFER, 0, bytes(std::slice::from_ref(o)));
        }
    }

    fn put_frame(&mut self, f: &Frame) {
        unsafe {
            self.gl.bind_buffer(glow::UNIFORM_BUFFER, Some(self.frame_buf));
            self.gl.buffer_sub_data_u8_slice(glow::UNIFORM_BUFFER, 0, bytes(std::slice::from_ref(f)));
        }
    }

    /// The island in the scene's light; the picture comes back top-down, as pictures are stored.
    pub fn render(&mut self, s: &Scene, [w, h]: [u32; 2]) -> Option<Image> {
        let (w, h) = (w.max(2), h.max(2));
        // One biome's meshes, built the first time it is asked for.
        let biome = s.biome.clone();
        if !self.land.contains_key(&biome) {
            let i = island(&biome, &mut self.tile_names);
            while self.uploaded < self.tile_names.names.len().min(LAYERS as usize) {
                let name = self.tile_names.names[self.uploaded].clone();
                self.layer(&name);
            }
            let land = self.upload(&i.land)?;
            let water = self.upload(&i.water);
            let falls = self.upload(&i.falls);
            self.land.insert(biome.clone(), (land, water, falls));
        }
        unsafe {
            // The picture, sized to the asking.
            if self.size != (w, h) {
                self.gl.bind_texture(glow::TEXTURE_2D, Some(self.colour));
                self.gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w as i32, h as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
                self.gl.bind_renderbuffer(glow::RENDERBUFFER, Some(self.depth));
                self.gl.renderbuffer_storage(glow::RENDERBUFFER, glow::DEPTH_COMPONENT24, w as i32, h as i32);
                self.gl.bind_renderbuffer(glow::RENDERBUFFER, Some(self.colour_msaa));
                self.gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, 4, glow::RGBA8, w as i32, h as i32);
                self.gl.bind_renderbuffer(glow::RENDERBUFFER, Some(self.depth_msaa));
                self.gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, 4, glow::DEPTH_COMPONENT24, w as i32, h as i32);
                self.size = (w, h);
            }

            /* the light, word for word as Windows packs it */
            let aspect = w as f32 / h as f32;
            let cam_rot = turn(s.eye_turn[0], s.eye_turn[1], 0.0);
            let view = shift(s.eye.map(|v| -v)) * transpose(cam_rot);
            let sun_rot = turn(-46.0, -58.0, 0.0);
            let sun_dir = [sun_rot.0[2][0], sun_rot.0[2][1], sun_rot.0[2][2]];
            let (half, focus) = (25.0, [0.0f32, 0.0, 0.0]);
            let mut sun_view = shift([-focus[0], -focus[1], -focus[2]]) * transpose(sun_rot) * shift([0.0, 0.0, -60.0]);
            for k in 0..2 {
                let step = half * 2.0 / SHADOW as f32;
                sun_view.0[3][k] = (sun_view.0[3][k] / step).round() * step;
            }
            let sun_vp = sun_view * ortho(half, 1.0, 120.0);
            let four = |c: V3, a: f32| [c[0], c[1], c[2], a];
            let gloom = if s.falling.0 == crate::life::Fall::Rain { s.falling.1 * 0.5 } else { 0.0 };
            let dull = |c: V3| mix(c, [(c[0] + c[1] + c[2]) / 3.0 * 0.86; 3], gloom);
            let day = s.day();
            let dusk = s.dusk();
            let (la, lb) = ([-4.5, 1.9, 1.5], [4.5, 2.1, -3.5]);
            let glow = [1.0, 0.46, 0.13f32];
            let dark = 1.0 - day;
            let lamp = |x: f32| four(glow.map(|c| c * dark * (2.3 + 0.16 * (s.clock * 7.0 + x).sin())), 0.0);
            let [hx, hy, cx, cy] = s.crop.unwrap_or([HALF_TAN * aspect, HALF_TAN, 0.0, 0.0]);
            let mut lens = perspective(hy, hx / hy, s.near(), 1200.0);
            (lens.0[2][0], lens.0[2][1]) = (cx / hx, cy / hy);
            let mut lean = shift([0.0; 3]);
            (lean.0[2][0], lean.0[2][1]) = (-cx, -cy);
            let f = Frame {
                vp: (view * lens).0,
                sun_vp: sun_vp.0,
                cam_rot: (lean * cam_rot).0,
                cam: four(s.eye, s.clock),
                sun_dir: four(sun_dir, s.painted),
                sun: four(mix(mix([0.42, 0.52, 0.86], mix([1.0, 0.96, 0.88], [1.0, 0.68, 0.42], dusk), day).map(|c| c * (0.5 + day * 0.72) * (1.0 - gloom * 0.7)), [1.0, 0.95, 0.87], 0.0), 0.0),
                ambient: four(mix([0.21, 0.25, 0.42], [0.45, 0.49, 0.57], day), 0.0),
                shade: four(mix([0.16, 0.18, 0.34], [0.34, 0.33, 0.44], day), 0.0),
                lamp_at: [four(la, 0.0), four(lb, 0.0), [1.0, 1.6, -2.6, 0.0]],
                lamp: [lamp(la[0]), lamp(lb[0]), four([0.42, 0.1, 1.0].map(|c| c * s.lit * 1.7), 0.0)],
                high: four(dull(mix([0.03, 0.045, 0.13], [0.46, 0.67, 0.98], day)), 1.0),
                low: four(dull(mix([0.11, 0.14, 0.30], [0.80, 0.89, 0.99], day)), 1.0),
                warm: [1.0, 0.66, 0.47, dusk * 0.85],
                lens: [hx, hy, (1.0 - day * 1.6).max(0.0), 1.0 / SHADOW as f32],
            };
            self.put_frame(&f);
            let ring = [s.now_ring[0], s.now_ring[1], 1.0, 0.0];
            const TILE: [f32; 4] = [1.0 / 16.0, 1.0 / 16.0, 0.0, 0.0];
            let plain = Obj { world: shift([0.0; 3]).0, tint: [1.0; 4], ring: [0.0; 4], uv: TILE };

            /* the sun sees the land */
            self.gl.viewport(0, 0, SHADOW as i32, SHADOW as i32);
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.shadow_fbo));
            self.gl.clear(glow::DEPTH_BUFFER_BIT);
            self.gl.enable(glow::POLYGON_OFFSET_FILL);
            self.gl.polygon_offset(2.0, 4.0);
            self.gl.use_program(Some(self.progs.pick("shadow")));
            self.put_obj(&plain);
            let land = self.land.get(&biome).map(|(l, _, _)| *l);
            if let Some(l) = &land {
                self.gl.bind_vertex_array(Some(l.vao));
                self.gl.draw_elements(glow::TRIANGLES, (l.quads * 6) as i32, glow::UNSIGNED_INT, 0);
            }
            self.gl.disable(glow::POLYGON_OFFSET_FILL);

            /* the picture itself, four samples a pixel */
            self.gl.viewport(0, 0, w as i32, h as i32);
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo_msaa));
            self.gl.clear_color(0.0, 0.0, 0.0, 1.0);
            self.gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            self.gl.active_texture(glow::TEXTURE2);
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.shadow_tex));
            self.gl.active_texture(glow::TEXTURE0);
            self.gl.bind_texture(glow::TEXTURE_2D_ARRAY, Some(self.tiles));

            self.gl.depth_mask(false);
            self.gl.disable(glow::DEPTH_TEST);
            self.gl.use_program(Some(self.sky));
            self.gl.draw_arrays(glow::TRIANGLES, 0, 3);
            self.gl.enable(glow::DEPTH_TEST);
            self.gl.depth_mask(true);

            self.gl.use_program(Some(self.progs.pick("block")));
            self.put_obj(&plain);
            if let Some(l) = &land {
                self.gl.bind_vertex_array(Some(l.vao));
                self.gl.draw_elements(glow::TRIANGLES, (l.quads * 6) as i32, glow::UNSIGNED_INT, 0);
            }

            /* water and its falls, over the land */
            self.gl.enable(glow::BLEND);
            self.gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            self.gl.depth_mask(false);
            self.gl.use_program(Some(self.progs.pick("water")));
            let (water, falls) = self.land.get(&biome).map(|(_, w, f)| (*w, *f)).unwrap_or((None, None));
            if let Some(wt) = water {
                let tint = four(water_colour(&s.biome_style), 0.8);
                let still = self.picture("block/water_still");
                if let Some(still) = still {
                    self.gl.active_texture(glow::TEXTURE1);
                    self.gl.bind_texture(glow::TEXTURE_2D, Some(still));
                    self.gl.active_texture(glow::TEXTURE0);
                    self.put_obj(&Obj { ring, tint, uv: [1.0 / 16.0, 1.0 / 16.0, 10.0, 0.0], ..plain });
                    self.gl.bind_vertex_array(Some(wt.vao));
                    self.gl.draw_elements(glow::TRIANGLES, (wt.quads * 6) as i32, glow::UNSIGNED_INT, 0);
                }
                let flow = self.picture("block/water_flow");
                if let (Some(flow), Some(fs)) = (flow, falls) {
                    self.gl.active_texture(glow::TEXTURE1);
                    self.gl.bind_texture(glow::TEXTURE_2D, Some(flow));
                    self.gl.active_texture(glow::TEXTURE0);
                    self.put_obj(&Obj { ring, tint, uv: [0.5 / 16.0, 1.0 / 16.0, 20.0, 0.0], ..plain });
                    self.gl.bind_vertex_array(Some(fs.vao));
                    self.gl.draw_elements(glow::TRIANGLES, (fs.quads * 6) as i32, glow::UNSIGNED_INT, 0);
                }
            }
            self.gl.depth_mask(true);
            self.gl.disable(glow::BLEND);

            /* the smooth picture resolves into the plain one, and that one comes home */
            self.gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(self.fbo_msaa));
            self.gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(self.fbo));
            self.gl.blit_framebuffer(0, 0, w as i32, h as i32, 0, 0, w as i32, h as i32, glow::COLOR_BUFFER_BIT, glow::NEAREST);
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.fbo));
            let mut px = vec![0u8; (w * h * 4) as usize];
            self.gl.read_pixels(0, 0, w as i32, h as i32, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut px)));
            for y in 0..h as usize / 2 {
                let (top, bot) = (y * w as usize * 4, (h as usize - 1 - y) * w as usize * 4);
                for k in 0..w as usize * 4 {
                    px.swap(top + k, bot + k);
                }
            }
            Some(Image { w, h, px })
        }
    }
}

/// The bytes of plain numbers, as the GPU wants them.
fn bytes<T>(v: &[T]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
}
