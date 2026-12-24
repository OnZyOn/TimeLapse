// Rozložení parametrů odpovídá Parametry::blok.
@group(0) @binding(0) var<uniform> p: array<vec4f,236>;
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

// 21.xy = fotografie bez okrajů, 232.w a 235.w = posun do textury.
fn pocatek()->vec2f {return vec2f(p[232].w,p[235].w);}
fn vzorek(x:vec2f)->vec3f {
    let a=textureSampleLevel(zdroj,filtr,x/vec2f(textureDimensions(zdroj)),0).rgb;
    return select(vec3f(0),a,abs(a)<=vec3f(65504));
}

@compute @workgroup_size(8,8)
fn retus(@builtin(global_invocation_id) id:vec3u){
    if any(id.xy>=textureDimensions(zdroj)){return;}
    let x=vec2f(id.xy)+0.5;
    var a=cti(vec2i(id.xy));
    for(var i=0;i<i32(p[18].z);i++){
        let q=p[104+2*i]+vec4f(pocatek(),pocatek());
        let r=p[105+2*i].x;
        let d=distance(x,q.xy);
        if d>=r {continue;}
        // Rozdíl průměrných barev na prstenci za okrajem retuše.
        var posun=vec3f(0);
        for(var j=0;j<12;j++){
            let u=f32(j)*0.523598776;
            let v=vec2f(cos(u),sin(u))*(r+1.);
            posun+=vzorek(q.xy+v)-vzorek(q.zw+v);
        }
        let b=vzorek(q.zw+x-q.xy)+posun/12.;
        a=mix(a,b,1.-smoothstep(0.65*r,r,d));
    }
    textureStore(cil,id.xy,vec4f(clamp(a,vec3f(-65504),vec3f(65504)),1));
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
    var b=a;
    if p[2].w>0. {
        b=mix(a,okoli(x,max(1.,p[8].w*0.0007),0.035+0.12*sqrt(abs(jas(a)))),p[2].w);
    }
    if p[18].y>0. {
        var suma=vec3f(0);
        let r=max(1.,p[8].w*0.0012);
        for(var i=-2;i<=2;i++){
            for(var j=-2;j<=2;j++){
                suma+=vzorek(vec2f(x)+0.5+vec2f(f32(i),f32(j))*r);
            }
        }
        let rozdil=suma/25.-b;
        b+=p[18].y*(rozdil-jas(rozdil));
    }
    textureStore(cil,x,vec4f(b,1));
}

// Kubické jádro Catmull a Rom. Při zmenšení rozšíříme podporu filtru.
// U velkých poměrů integrujeme příspěvky přes plochu pixelu.
fn jadro(t:f32)->f32 {
    let x=min(abs(t),2.);
    return select(2.+x*(-4.+x*(2.5-0.5*x)),1.+x*x*(1.5*x-2.5),x<1.);
}
fn prevzorkuj(q:vec2f,m:vec4f)->vec3f {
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
fn stabilizovany_vzorek(uv:vec2f)->vec3f {
    let r=p[232].z;
    let k=p[232].y;
    let b=(vec2f(p[233].w,p[234].w)+uv.x*p[0].xy+uv.y*p[0].zw)/r;
    let a=p[233].xyz;
    let d=p[234].xyz;
    let e=p[235].xyz;
    let bod=vec3f(b,1);
    let w=dot(e,bod);
    let kraj=vec2f(textureDimensions(zdroj))-1.;
    if !(w>0.000001) {
        return cti(vec2i(kraj));
    }
    let h=vec2f(dot(a,bod),dot(d,bod))/w;
    let faktor=1.+k*dot(h,h);
    let q=h*faktor*r+p[21].xy*0.5-0.5+pocatek();
    // Při přetečení nesmí NaN vstoupit do výpočtu podpory filtru.
    if any((bitcast<vec2u>(q)&vec2u(0x7fffffffu))>vec2u(0x7f800000u)) {
        return cti(vec2i(kraj));
    }

    // Řetězové pravidlo pro homografii a radiální zkreslení.
    // Poloměr se v derivaci vykrátí při převodu zpět na pixely.
    let j=mat2x2f(vec2f(a.x,d.x)-h*e.x,vec2f(a.y,d.y)-h*e.y);
    let x=j*p[0].xy/w;
    let y=j*p[0].zw/w;
    let dx=faktor*x+(2.*k*dot(h,x))*h;
    let dy=faktor*y+(2.*k*dot(h,y))*h;
    let q_omezene=clamp(q,vec2f(0),kraj);
    let mez=max(p[21].x,p[21].y);
    if !all(abs(vec4f(dx,dy))<=vec4f(mez)) {
        return cti(vec2i(round(q_omezene)));
    }

    // Hlavní osy stopy jsou vlastní vektory J*J^T.
    let u=vec2f(dx.x,dy.x);
    let v=vec2f(dx.y,dy.y);
    let rozdil=dot(u,u)-dot(v,v);
    let smes=2.*dot(u,v);
    var osa=vec2f(1,0);
    if rozdil!=0. || smes!=0. {
        let uhel=0.5*atan2(smes,rozdil);
        osa=vec2f(cos(uhel),sin(uhel));
    }
    let kolmice=vec2f(-osa.y,osa.x);
    let meritko=vec2f(length(vec2f(dot(osa,dx),dot(osa,dy))),
                      length(vec2f(dot(kolmice,dx),dot(kolmice,dy))));
    return prevzorkuj(q_omezene,vec4f(meritko,osa.x,-osa.y));
}
@compute @workgroup_size(8,8)
fn geometrie(@builtin(global_invocation_id) id:vec3u){
    if any(id.xy>=vec2u(p[1].zw)){return;}
    let uv=vec2f(id.xy)+0.5;
    var a:vec3f;
    if p[232].x!=0. {
        a=stabilizovany_vzorek(uv);
    }else if all(p[0]==vec4f(1,0,0,1)) && all(p[1].xy==vec2f(0)) {
        a=cti(vec2i(id.xy)+vec2i(pocatek()));
    }else{
        a=prevzorkuj(p[1].xy+uv.x*p[0].xy+uv.y*p[0].zw-0.5+pocatek(),p[9]);
    }
    if any(p[3].rgb!=vec3f(1)){
        a=vyvaz(a,p[3].rgb);
    }
    a=max(a*p[2].rgb,vec3f(0));
    if p[3].w!=0. {
        let svetlo=p[4].rgb;
        let hustota=saturate(dno(a/max(svetlo,vec3f(0.001))));
        let zisk=exp2(p[3].w*(0.16+0.72*hustota))-1.;
        let rozdil=(a-svetlo)*zisk;
        a+=rozdil/(1.+max(-rozdil,vec3f(0))/max(a,vec3f(0.000001)));
    }
    textureStore(cil,id.xy,vec4f(clamp(a,vec3f(0),vec3f(65504)),1));
}

fn vyvaz(a:vec3f,zisky:vec3f)->vec3f{
        let lms=mat3x3f(vec3f(0.6401244,-0.02770944,0.00678272),vec3f(0.3055349,1.0542916,-0.01191344),vec3f(-0.00428008,0.01385417,1.0948976))*a;
        return mat3x3f(vec3f(1.542725,0.04066648,-0.00911445),vec3f(-0.44695142,0.93658687,0.01295967),vec3f(0.01168614,-0.01169204,0.91312783))*(lms*zisky);
}
fn rec709(a:vec3f)->vec3f{
    return mat3x3f(vec3f(1.660491,-0.124550,-0.018151),vec3f(-0.587641,1.1329,-0.100579),vec3f(-0.072850,-0.008350,1.118730))*a;
}
fn rec2020(a:vec3f)->vec3f{
    return mat3x3f(vec3f(0.627404,0.069097,0.0163916),vec3f(0.329283,0.919540,0.0880132),vec3f(0.043313,0.011363,0.8955952))*a;
}
fn do_lab(a:vec3f)->vec3f{
    let lms=mat3x3f(vec3f(0.41222147,0.2119035,0.08830246),vec3f(0.53633254,0.68069955,0.28171884),vec3f(0.05144599,0.10739696,0.6299787))*rec709(a);
    let lab=mat3x3f(vec3f(0.21045426,1.9779985,0.025904),vec3f(0.7936178,-2.4285922,0.78277177),vec3f(-0.00407205,0.4505937,-0.80867577))*pow(max(lms,vec3f(0)),vec3f(1./3.));
    return lab;
}
fn barvy(a:vec3f)->vec3f{
    let lab=do_lab(a);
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
    return z_lab(b);
}
fn z_lab(b:vec3f)->vec3f{
    let v=mat3x3f(vec3f(1),vec3f(0.39633778,-0.10556135,-0.08948418),vec3f(0.21580376,-0.06385417,-1.29148555))*b;
    return rec2020(mat3x3f(vec3f(4.0767417,-1.268438, -0.00419609),vec3f(-3.3077116,2.6097574,-0.7034186),vec3f(0.23096994,-0.3413194,1.7076147))*(v*v*v));
}

fn uzel(k:u32,i:u32)->f32 {
    return p[k+i/4u][i%4u];
}
fn sklon(k:u32,i:u32)->f32 {
    if i==0u {return uzel(k,1)-uzel(k,0);}
    if i==4u {return uzel(k,4)-uzel(k,3);}
    let a=uzel(k,i)-uzel(k,i-1u);
    let b=uzel(k,i+1u)-uzel(k,i);
    return 2.*a*b/max(a+b,0.000001);
}

// Od 0,99 plynule k jedné. Pro bílou je ztráta 0,005 lineárně.
// Křivka je pevná, bez závislosti na maximu snímku.
fn ton(a:vec3f)->vec3f{
    let y=max(jas(a),0.000001);
    let nad=max(y-0.99,0.);
    let b=min(y,0.99)+nad/(1.+100.*nad);
    if p[31].w>0. {
        return (a/y)*b;
    }
    var t=b*4.;
    if p[6].x!=0. {
        let k=exp2(0.75*p[6].x);
        let svetle=0.18*pow(b/0.18,k);
        let tmave=0.82*pow(max(0.,1.-b)/0.82,k);
        t=4.*svetle/(svetle+tmave);
    }
    return (a/y)*max(krivka(7u,t)-p[7].x,0.)+p[7].x;
}

fn krivka(k:u32,t:f32)->f32{
    let i=min(u32(t),3u);
    // Monotónní kubická interpolace s harmonickými sklony.
    let f=t-f32(i);
    return mix(uzel(k,i),uzel(k,i+1u),f*f*(3.-2.*f))
          +f*(1.-f)*((1.-f)*sklon(k,i)-f*sklon(k,i+1u));
}

// Uživatelská křivka má nad bílou lineární pokračování se stejnou tečnou.
fn ton_raw(a:vec3f)->vec3f{
    if p[6].x==0. && all(p[7]==vec4f(0.,0.25,0.5,0.75)) && p[8].x==1. {
        return a;
    }
    let y=jas(a);
    if y<=0. {return vec3f(uzel(7u,0));}
    var b=y;
    if p[6].x!=0. {
        b=0.18*pow(y/0.18,exp2(0.75*p[6].x));
    }
    let v=krivka(7u,4.*min(b,1.))+4.*sklon(7u,4u)*max(b-1.,0.);
    return (a/y)*max(v-uzel(7u,0),0.)+uzel(7u,0);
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


fn kanal(k:u32,v:f32)->f32{
    if p[k+1u].y==0. {return v;}
    return krivka(k,4.*saturate(v))+4.*sklon(k,4u)*max(v-1.,0.);
}

fn tonovani(a:vec3f)->vec3f{
    let lab=do_lab(a);
    let l=lab.x+p[28].w;
    let r=p[29].w;
    let s=1.-smoothstep(0.35-r,0.35+r,l);
    let h=smoothstep(0.72-r,0.72+r,l);
    let z=p[28].xyz*s+p[29].xyz*(1.-s-h)+p[30].xyz*h+p[31].xyz;
    if all(z==vec3f(0)){return a;}
    return z_lab(lab+z);
}

fn mistni(x:vec2u,a:vec3f)->vec3f{
    let uv=vec2f(x)+0.5;
    let bod=p[1].xy+uv.x*p[0].xy+uv.y*p[0].zw;
    let y=jas(a);
    var tonove=vec4f(0);
    var barevne=vec4f(0);
    for(var i=0;i<i32(p[18].w);i++){
        let k=32+6*i;
        let q=p[k];
        let r=p[k+1];
        let j=p[k+2];
        let d=bod-q.xy;
        let u=dot(d,q.zw);
        var w=saturate(0.5+u/r.x);
        if r.y>0. {
            let v=dot(d,vec2f(-q.w,q.z));
            w=1.-smoothstep(1.-max(0.0001,r.z),1.,length(vec2f(u,v)/r.xy));
        }
        w=mix(w,1.-w,p[k+5].x)*r.w;
        if j.w>0. {
            let l=saturate(y);
            let rozsah=smoothstep(j.x-j.z,j.x,l)*(1.-smoothstep(j.y,j.y+j.z,l));
            w*=mix(1.,rozsah,j.w);
        }
        tonove+=w*p[k+3];
        barevne+=w*p[k+4];
    }
    if all(tonove==vec4f(0)) && all(barevne==vec4f(0)){return a;}
    var b=a*exp2(clamp(tonove.x,-24.,24.));
    if tonove.y!=0. {
        let l=max(0.000001,jas(b));
        b*=0.18*pow(l/0.18,exp2(0.75*clamp(tonove.y,-1.,1.)))/l;
    }
    if any(tonove.zw!=vec2f(0)) || barevne.w!=0. {
        let zaklad=jas(okoli(x,max(1.,p[1].w*0.006),0.09+y*0.65));
        let zony=vec2f(smoothstep(0.16,0.75,zaklad),1.-smoothstep(0.025,0.36,zaklad));
        b*=exp2(dot(tonove.zw,zony)*0.95+barevne.w*(y-zaklad)/(0.05+y+zaklad)*1.5);
    }
    if any(barevne.xy!=vec2f(0)){
        b=vyvaz(b,exp2(barevne.x*vec3f(0.19,-0.06,-0.66)+barevne.y*vec3f(0.12,-0.23,0.18)));
    }
    b+=max(-1.,barevne.z)*(b-jas(b));
    return clamp(b,vec3f(0),vec3f(65504));
}

@compute @workgroup_size(8,8)
fn lokalni(@builtin(global_invocation_id) id:vec3u){
    let x=id.xy;
    if any(x>=textureDimensions(zdroj)){return;}
    textureStore(cil,x,vec4f(mistni(x,cti(vec2i(x))),1));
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
    if p[19].x!=0. {
        let y=jas(cti(vec2i(x)));
        let jemny=jas(okoli(x,max(1.,p[1].w*0.0015),0.09+y*0.65));
        a*=exp2(p[19].x*(y-jemny)/(0.05+y+jemny)*2.);
    }
    if p[18].x>0. {
        a=ton_raw(a);
    }else{
        a=ton(a);
    }
    if p[23].y+p[25].y+p[27].y>0. {
        a=vec3f(kanal(22,a.r),kanal(24,a.g),kanal(26,a.b));
    }
    if p[8].z>0.{a=barvy(a);}
    if p[30].w>0. {a=tonovani(a);}
    if p[6].w!=0. {
        let d=(vec2f(x)+0.5)/p[1].zw*2.-1.;
        if all(p[20].xyz==vec3f(0)){
            a*=exp2(p[6].w*dot(d,d)*0.9);
        }else{
            let kruh=d*p[1].zw/max(p[1].z,p[1].w);
            let hranaty=max(d.x*d.x,d.y*d.y);
            let r=mix(dot(d,d),select(hranaty,dot(kruh,kruh),p[20].y>0.),abs(p[20].y));
            let t=saturate(r*0.5*exp2(-p[20].x*1.5));
            a*=exp2(p[6].w*1.8*pow(t,exp2(-p[20].z*1.5)));
        }
    }
    // Kontrast a vinětace mohou překročit rozsah mezitextury.
    if p[18].x>0. {a=clamp(a,vec3f(-65504),vec3f(65504));}
    textureStore(cil,x,vec4f(a,1));
}

fn vystup(x:vec2u)->vec3f{
    var a=cti(vec2i(x));
    if p[8].y>0.{
        let rozdil=a-okoli(x,max(1.,p[1].w*0.00075)*p[19].y,0.45);
        var pridavek=p[8].y*1.7*rozdil/(1.+6.*abs(rozdil));
        if p[19].z>0. {
            let mez=p[19].z*0.075;
            pridavek*=smoothstep(mez*0.25,mez,abs(jas(rozdil)));
        }
        a+=pridavek;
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
fn roh(bod:vec2u,semeno:u32)->f32{
    var h=bod.x*1597334677u+bod.y*3812015801u+semeno*747796405u;
    h=(h^(h>>16u))*2246822519u;
    h=(h^(h>>13u))*3266489917u;
    return f32(h^(h>>16u))/4294967296.-0.5;
}
fn sum_zrna(x:vec2f,semeno:u32)->f32{
    let b=vec2u(x);
    let t=smoothstep(vec2f(0.),vec2f(1.),fract(x));
    return mix(mix(roh(b,semeno),roh(b+vec2u(1,0),semeno),t.x),
               mix(roh(b+vec2u(0,1),semeno),roh(b+vec2u(1,1),semeno),t.x),t.y);
}
fn srgb(x:vec2u)->vec4f{
    let a=vystup(x);
    var b=select(12.92*a,1.055*pow(a,vec3f(1./2.4))-0.055,a>vec3f(0.0031308));
    if p[19].w>0. {
        let velikost=p[1].w*(0.00045+p[20].w*0.00004);
        let bod=(vec2f(x)+0.5)/velikost;
        let semeno=u32(p[21].z)+(u32(p[21].w)<<16u);
        let sum=1.2*(sum_zrna(bod,semeno)+0.5*sum_zrna(bod*2.,semeno+1u));
        let l=jas(b);
        b+=sum*p[19].w*l*(1.-l)*0.65;
    }
    return vec4f(b,1);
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
