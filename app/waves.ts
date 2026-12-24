export const waves = `
uniform float2 size;
uniform float time;
uniform float pulse;

// A ruled surface between two phase-shifted waves. Resolve its strands
// analytically, fading to a continuous veil where they converge.
float3 silk(float y, float a, float b, float px, float3 tint) {
    float span = abs(b-a) + px;
    float v = (y-min(a,b))/span;
    float edge = min(abs(y-a),abs(y-b));
    float d = max(0.,abs(y-.5*(a+b))-.5*span);
    float density = 1.-smoothstep(0.,px*1.2,d);
    float strand = abs(fract(v*26.+.5)-.5)*span/26.;
    float lines = (1.-smoothstep(0.,px*1.15,strand))*smoothstep(25.,94.,span/px);
    float rim = exp(-edge*135.);
    float fold = 1.-smoothstep(.01,.22,span);
    float light = (.09+.13*fold+lines*.42)*density;
    light += (.12+.13*fold)*exp(-d*20.) + rim*.44;
    float gleam = (1.-smoothstep(.0,px*1.55,edge))*.46;
    return tint*light + mix(tint,float3(1.),.42)*gleam;
}

half4 main(float2 xy) {
    float scale = max(360.,min(size.x,size.y));
    float2 p = (xy-size*.5)/scale;
    float t = time*.26;
    float2 uv = xy/size;
    float px = 1./scale;
    float x = p.x, y = p.y;
    float3 sky = float3(.025,.036,.105);
    float2 violet = p-float2(.43+.12*sin(t),.13);
    float2 cobalt = p-float2(-.47,.21+.17*cos(t));
    sky += float3(.26,.09,.45)*exp(-3.1*dot(violet,violet));
    sky += float3(.022,.21,.53)*exp(-3.2*dot(cobalt,cobalt));
    sky += float3(.04,.095,.18)*exp(-4.*length(p+float2(.2,.34)));
    // Sparse pinpoints in the negative space.
    float2 grid=xy/28.;
    float2 cell=floor(grid);
    float3 seed = fract(cell.xyx*float3(.1031,.11369,.13787));
    seed += dot(seed, seed.yzx+19.19);
    float h=fract((seed.x+seed.y)*seed.z);
    float2 dust=fract(grid)-.1-.8*fract(h*float2(37.,113.));
    sky += (.38+.23*sin(t*3.+h*19.))*smoothstep(.60,1.,h)*exp(-dot(dust,dust)*950.);
    // A tap sends a circular displacement through the moving threads.
    float age = time-pulse;
    float2 delta = p-float2(0.,94.*px);
    float radius = length(delta);
    float wave = (radius-age*.67)*23.;
    float wake = exp(-abs(wave)*.7-age*2.6);
    y += .042*wake*sin(wave)*delta.y/(radius+.01);
    sky += float3(.18,.35,.49)*wake;
    float u = x + .07*sin(t*.83);
    float a = .29 + .14*sin(4.7*u+t) - .34*u;
    float b = .225 - .15*sin(4.2*u-1.1*t+.4) - .28*u;
    float c = .36 - .21*sin(3.8*u+t*.63+.19) + .2*u;
    float d = .16 + .25*sin(3.3*u-.7*t+1.1) + .12*u;
    float3 cool = mix(float3(.13,.87,1.),float3(.48,.24,1.),smoothstep(-.6,.28,x));
    float3 warm = mix(float3(.19,.32,1.),float3(1.,.32,.56),smoothstep(-.25,.55,x));
    float3 fabric = silk(y,a,b,px,cool) + silk(y,c,d,px,warm)*.74;
    // Keep the logo and type legible as the crests travel across them.
    float2 dp = xy-size*.5;
    float calm = smoothstep(.62,1.32,length((dp+float2(0.,58.))/float2(144.,100.)));
    sky += fabric*(.035+.965*calm);
    float shadow = length(float2(max(0.,abs(dp.x)-47.),dp.y-101.));
    sky *= .53+.47*smoothstep(12.,67.,shadow);
    sky *= 1.-.35*dot(uv-.5,uv-.5);
    return half4(half3(sky),1.);
}
`;
