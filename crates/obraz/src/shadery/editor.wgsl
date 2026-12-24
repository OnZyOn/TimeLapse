// Rozložení parametrů odpovídá Parametry::blok.
@group(0) @binding(0) var<uniform> p: array<vec4f,19>;
@group(0) @binding(1) var zdroj: texture_2d<f32>;
@group(0) @binding(2) var cil: texture_storage_2d<rgba16float,write>;
@group(0) @binding(3) var filtr: sampler;
@group(0) @binding(4) var obrazovka: texture_storage_2d<rgba8unorm,write>;
@group(0) @binding(5) var soubor: texture_storage_2d<rgba16uint,write>;

fn jas(a:vec3f)->f32 {return dot(a,vec3f(0.2627,0.678,0.0593));}
fn vrchol(a:vec3f)->f32 {return max(max(a.r,a.g),a.b);}
fn dno(a:vec3f)->f32 {return min(min(a.r,a.g),a.b);}
fn cti(x:vec2i)->vec3f {
    let a=textureLoad(zdroj,clamp(x,vec2i(0),vec2i(textureDimensions(zdroj))-1),0).rgb;
    return select(vec3f(0),a,abs(a)<=vec3f(65504));
}

// Dvoustranný filtr s poloměrem podle výšky viditelného výřezu.
fn okoli(x:vec2u,r:f32,sigma:f32)->vec3f {
    let stred=cti(vec2i(x));
    var suma=stred*4;
    var vaha=4.0;
    for(var i=-1;i<=1;i++){
        for(var j=-1;j<=1;j++){
            if i==0 && j==0 {continue;}
            let uv=(vec2f(x)+0.5+vec2f(f32(i),f32(j))*r)/vec2f(textureDimensions(zdroj));
            let a=textureSampleLevel(zdroj,filtr,uv,0).rgb;
            let b=select(stred,a,abs(a)<=vec3f(65504));
            let z=(b-stred)/sigma;
            let w=f32(3-i*i-j*j)/(1+dot(z,z));
            suma+=b*w;
            vaha+=w;
        }
    }
    return suma/vaha;
}
@compute @workgroup_size(8,8)
fn odsum(@builtin(global_invocation_id) id:vec3u){
    let x=id.xy;
    if any(x>=textureDimensions(zdroj)){return;}
    let a=cti(vec2i(x));
    let b=okoli(x,max(1.,p[8].w*0.0007),0.035+0.12*sqrt(abs(jas(a))));
    textureStore(cil,x,vec4f(mix(a,b,p[2].w),1));
}

// Kubické jádro Catmull a Rom. Při zmenšení rozšíříme podporu filtru.
// U velkých poměrů integrujeme příspěvky přes plochu pixelu.
fn jadro(t:f32)->f32 {
    let x=min(abs(t),2.);
    return select(2.+x*(-4.+x*(2.5-0.5*x)),1.+x*x*(1.5*x-2.5),x<1.);
}
fn prevzorkuj(q:vec2f)->vec3f {
    let m=p[9];
    if all(m.xy==vec2f(1)) && all(abs(q-round(q))<vec2f(0.0001)){return cti(vec2i(round(q)));}
    let s=max(vec2f(1),m.xy);
    let plocha=max(s.x,s.y)>4.;
    let polomer=select(s*2,s*0.5+0.5,plocha);
    let mez=abs(m.z)*polomer+abs(m.w)*polomer.yx;
    let od=vec2i(ceil(q-mez));
    let doBodu=vec2i(floor(q+mez));
    var suma=vec3f(0);
    var vaha=0.;
    for(var j=od.y;j<=doBodu.y;j++){
        for(var i=od.x;i<=doBodu.x;i++){
            let x=vec2i(i,j);
            let d=vec2f(x)-q;
            let a=abs(m.z*d+m.w*vec2f(-d.y,d.x));
            var w:f32;
            if plocha {
                let b=saturate(polomer-a);
                w=b.x*b.y;
            }else{
                w=jadro(a.x/s.x)*jadro(a.y/s.y);
            }
            suma+=cti(x)*w;
            vaha+=w;
        }
    }
    return suma/max(vaha,0.00001);
}
@compute @workgroup_size(8,8)
fn geometrie(@builtin(global_invocation_id) id:vec3u){
    if any(id.xy>=vec2u(p[1].zw)){return;}
    let uv=vec2f(id.xy)+0.5;
    var a=prevzorkuj(p[1].xy+uv.x*p[0].xy+uv.y*p[0].zw-0.5);
    if any(p[3].rgb!=vec3f(1)){
        let lms=mat3x3f(vec3f(0.6401244,-0.02770944,0.00678272),vec3f(0.3055349,1.0542916,-0.01191344),vec3f(-0.00428008,0.01385417,1.0948976))*a;
        a=mat3x3f(vec3f(1.542725,0.04066648,-0.00911445),vec3f(-0.44695142,0.93658687,0.01295967),vec3f(0.01168614,-0.01169204,0.91312783))*(lms*p[3].rgb);
    }
    a=max(a*p[2].rgb,vec3f(0));
    let svetlo=p[4].rgb;
    let hustota=saturate(dno(a/max(svetlo,vec3f(0.001))));
    let zisk=exp2(p[3].w*(0.16+0.72*hustota))-1.;
    let rozdil=(a-svetlo)*zisk;
    a+=rozdil/(1.+max(-rozdil,vec3f(0))/max(a,vec3f(0.000001)));
    textureStore(cil,id.xy,vec4f(clamp(a,vec3f(0),vec3f(65504)),1));
}

fn rec709(a:vec3f)->vec3f{
    return mat3x3f(vec3f(1.660491,-0.124550,-0.018151),vec3f(-0.587641,1.1329,-0.100579),vec3f(-0.072850,-0.008350,1.118730))*a;
}
fn rec2020(a:vec3f)->vec3f{
    return mat3x3f(vec3f(0.627404,0.069097,0.0163916),vec3f(0.329283,0.919540,0.0880132),vec3f(0.043313,0.011363,0.8955952))*a;
}
fn barvy(a:vec3f)->vec3f{
    let lms=mat3x3f(vec3f(0.41222147,0.2119035,0.08830246),vec3f(0.53633254,0.68069955,0.28171884),vec3f(0.05144599,0.10739696,0.6299787))*rec709(a);
    let lab=mat3x3f(vec3f(0.21045426,1.9779985,0.025904),vec3f(0.7936178,-2.4285922,0.78277177),vec3f(-0.00407205,0.4505937,-0.80867577))*pow(max(lms,vec3f(0)),vec3f(1./3.));
    let c=length(lab.yz);
    if c<0.00001{return a;}
    let h=atan2(lab.z,lab.y);
    var z=vec3f(0);
    var soucet=0.;
    for(var i=10;i<18;i++){
        let delta=abs(degrees(h)-p[i].w);
        let w=1.-smoothstep(0.,46.,abs(delta-360.*round(delta/360.)));
        z+=p[i].xyz*w;
        soucet+=w;
    }
    z*=smoothstep(0.,0.035,c)/max(soucet,0.0001);
    let u=h+z.x*0.55;
    let chroma=c*(1.+p[6].z)*(1.+z.y)*exp2(p[6].y/(1.+8.*c));
    let b=vec3f(lab.x*exp2(z.z*0.35),chroma*cos(u),chroma*sin(u));
    let v=mat3x3f(vec3f(1),vec3f(0.39633778,-0.10556135,-0.08948418),vec3f(0.21580376,-0.06385417,-1.29148555))*b;
    return rec2020(mat3x3f(vec3f(4.0767417,-1.268438, -0.00419609),vec3f(-3.3077116,2.6097574,-0.7034186),vec3f(0.23096994,-0.3413194,1.7076147))*(v*v*v));
}

fn uzel(i:u32)->f32 {
    return p[7u+i/4u][i%4u];
}
fn sklon(i:u32)->f32 {
    if i==0u {return uzel(1)-uzel(0);}
    if i==4u {return uzel(4)-uzel(3);}
    let a=uzel(i)-uzel(i-1u);
    let b=uzel(i+1u)-uzel(i);
    return 2.*a*b/max(a+b,0.000001);
}

// Od 0,99 plynule k jedné. Pro bílou je ztráta 0,005 lineárně.
// Křivka je pevná, bez závislosti na maximu snímku.
fn ton(a:vec3f)->vec3f{
    let y=max(jas(a),0.000001);
    let nad=max(y-0.99,0.);
    let b=min(y,0.99)+nad/(1.+100.*nad);
    let k=exp2(0.75*p[6].x);
    var t=b*4.;
    if p[6].x!=0. {
        let svetle=0.18*pow(b/0.18,k);
        let tmave=0.82*pow(max(0.,1.-b)/0.82,k);
        t=4.*svetle/(svetle+tmave);
    }
    return (a/y)*max(krivka(t)-p[7].x,0.)+p[7].x;
}

fn krivka(t:f32)->f32{
    let i=min(u32(t),3u);
    // Monotónní kubická interpolace s harmonickými sklony.
    let f=t-f32(i);
    return mix(uzel(i),uzel(i+1u),f*f*(3.-2.*f))
          +f*(1.-f)*((1.-f)*sklon(i)-f*sklon(i+1u));
}

// Uživatelská křivka má nad bílou lineární pokračování se stejnou tečnou.
fn ton_raw(a:vec3f)->vec3f{
    if p[6].x==0. && all(p[7]==vec4f(0.,0.25,0.5,0.75)) && p[8].x==1. {
        return a;
    }
    let y=jas(a);
    if y<=0. {return vec3f(uzel(0));}
    var b=y;
    if p[6].x!=0. {
        b=0.18*pow(y/0.18,exp2(0.75*p[6].x));
    }
    let v=krivka(4.*min(b,1.))+4.*sklon(4u)*max(b-1.,0.);
    return (a/y)*max(v-uzel(0),0.)+uzel(0);
}

fn raw_krivka(x:vec3f)->vec3f{
    return x*((x+0.168)/(x*(x+0.23515)+0.21));
}

fn vystup_raw(rgb:vec3f)->vec3f{
    let a=max(rgb,vec3f(0));
    let y=jas(a);
    if y<=0. {return a;}
    let v=raw_krivka(vec3f(y)).x;
    let b=raw_krivka(a);
    // Obě složky směsi mají stejný výstupní jas.
    return mix(a*(v/y),b*(v/jas(b)),0.25);
}

@compute @workgroup_size(8,8)
fn uprava(@builtin(global_invocation_id) id:vec3u){
    let x=id.xy;
    if any(x>=textureDimensions(zdroj)){return;}
    var a=cti(vec2i(x));
    if any(p[5]!=vec4f(0)) || p[4].w!=0. {
        let y=jas(a);
        let zaklad=jas(okoli(x,max(1.,p[1].w*0.006),0.09+y*0.65));
        let svetla=smoothstep(0.16,0.75,zaklad);
        let stiny=1.-smoothstep(0.025,0.36,zaklad);
        let masky=vec4f(svetla,stiny,smoothstep(0.46,1.,zaklad),1.-smoothstep(0.,0.13,zaklad));
        a*=exp2(dot(p[5],masky)*0.95);
        a*=exp2(p[4].w*(y-zaklad)/(0.05+y+zaklad)*1.5);
    }
    if p[18].x>0. {
        a=ton_raw(a);
    }else{
        a=ton(a);
    }
    if p[8].z>0.{a=barvy(a);}
    let d=(vec2f(x)+0.5)/p[1].zw*2.-1.;
    a*=exp2(p[6].w*dot(d,d)*0.9);
    // Kontrast a vinětace mohou překročit rozsah mezitextury.
    if p[18].x>0. {a=clamp(a,vec3f(-65504),vec3f(65504));}
    textureStore(cil,x,vec4f(a,1));
}

fn vystup(x:vec2u)->vec3f{
    var a=cti(vec2i(x));
    if p[8].y>0.{
        let rozdil=a-okoli(x,max(1.,p[1].w*0.00075),0.45);
        a+=p[8].y*1.7*rozdil/(1.+6.*abs(rozdil));
    }
    if p[18].x>0. {a=vystup_raw(a);}
    let b=rec709(a);
    let y=saturate(jas(a));
    // Měkké stažení chromatičnosti směrem k neutrální ose.
    let presah=max(-dno(b),vrchol(b)-1.);
    let v=smoothstep(0.,0.09,presah);
    let k=min(y/max(0.000001,y-dno(b)),(1.-y)/max(0.000001,vrchol(b)-y));
    return saturate(mix(b,vec3f(y),v*(1.-saturate(k))));
}
fn srgb(x:vec2u)->vec4f{
    let a=vystup(x);
    return vec4f(select(12.92*a,1.055*pow(a,vec3f(1./2.4))-0.055,a>vec3f(0.0031308)),1);
}
@compute @workgroup_size(8,8)
fn nahled(@builtin(global_invocation_id) id:vec3u){
    if all(id.xy<textureDimensions(zdroj)){textureStore(obrazovka,id.xy,srgb(id.xy));}
}
@compute @workgroup_size(8,8)
fn export16(@builtin(global_invocation_id) id:vec3u){
    if all(id.xy<textureDimensions(zdroj)){textureStore(soubor,id.xy,vec4u(round(saturate(srgb(id.xy))*65535.)));}
}
@compute @workgroup_size(8,8)
fn mereni(@builtin(global_invocation_id) id:vec3u){
    if all(id.xy<textureDimensions(zdroj)){textureStore(cil,id.xy,vec4f(rec2020(vystup(id.xy)),1));}
}
