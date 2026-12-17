// Run node examples/living/screens.mjs with librsvg installed.
// Draw type and controls at panel resolution, including the small status bars.
import {execFileSync as run} from 'node:child_process';
import {fileURLToPath} from 'node:url';
import {readFileSync} from 'node:fs';

let svg = '';
function output(file, w, h, scale) {
  const input = `<svg xmlns="http://www.w3.org/2000/svg" width="${w*scale}" height="${h*scale}" viewBox="0 0 ${w} ${h}" font-family="Helvetica Neue, sans-serif" fill="white">${svg}</svg>`;
  run('rsvg-convert', ['-o', fileURLToPath(new URL(file+'.png',import.meta.url))], {input});
  svg = '';
}
function box(x,y,w,h,fill,r=0) {
  svg += `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${r}" fill="${fill}"/>`;
}
function circle(x,y,r,fill='white') {
  svg += `<circle cx="${x}" cy="${y}" r="${r}" fill="${fill}"/>`;
}
function path(d,fill='white',stroke='none',width=1) {
  svg += `<path d="${d}" fill="${fill}" stroke="${stroke}" stroke-width="${width}" stroke-linecap="round" stroke-linejoin="round"/>`;
}
function text(x,y,value,size=14,weight=400,color='white',anchor='start') {
  svg += `<text x="${x}" y="${y}" font-size="${size}" font-weight="${weight}" fill="${color}" text-anchor="${anchor}">${value}</text>`;
}
function gradient(name, colors, x=0) {
  svg += `<linearGradient id="${name}" x2="${x}" y2="1">${colors.map((c,i)=>`<stop offset="${i/(colors.length-1)}" stop-color="${c}"/>`).join('')}</linearGradient>`;
  return 'url(#'+name+')';
}
function status(x,y) {
  svg += `<g transform="translate(${x},${y})">`;
  for (let i=0;i<4;i++) box(4*i,9-i*2.7,3,3+i*2.7,'white',1);
  path('M21 3Q28 -3 35 3M23 6Q28 2 33 6M26 9Q28 7 30 9','none','white',2);
  circle(28,11,1);
  box(42,0,24,12,'#ffffff70',3);box(44,2,17,8,'white',1.5);box(67,4,1.5,4,'white',1);
  svg+='</g>';
}
function notebook() {
  const source=readFileSync(new URL('../motor.mesh',import.meta.url),'utf8').split('\n').slice(0,30);
  box(0,0,1600,1040,gradient('desktop',['#134ba2','#7544bd','#c07dba'],.6));
  box(0,0,1600,34,'#0f193988');
  text(24,22,'Code     File     Edit     Selection     View     Go     Run     Terminal     Window     Help',15,500);
  text(1510,22,'Wed 16 Dec     22:38',15,500,'white','end');status(1519,11);
  box(23,51,1554,962,'#1b2134',14);
  ['#ff5f5a','#ffbe38','#26ca4b'].forEach((c,i)=>circle(48+i*23,73,7,c));
  box(494,59,612,28,'#333b52',6);text(800,79,'motor.mesh     —     Meshwright',16,500,'#e6ecff','middle');
  box(25,97,286,891,'#161c2b');box(311,97,1265,891,'#242b41');
  text(45,130,'EXPLORER',14,600,'#a8b6d2');
  const files=['⌄  MESHWRIGHT','   ›  docs','   ⌄  examples','      ›  components','      ›  living','      ›  materials','      ›  setup','      LivingRoom.mesh','      motor.mesh','      Setup.mesh','   ›  src','   ›  tests','   ›  viewer','   Cargo.toml','   README.md'];
  svg+='<g xml:space="preserve">';
  files.forEach((f,i)=>{
    const y=174+32*i;
    if(i===8)box(25,y-22,286,31,'#334566');
    text(43,y,f,18,500,i===8?'#fff':i<7?'#92b9ec':'#bdc9e6');
  });
  svg+='</g>';
  box(311,97,205,3,'#64d6ff');text(336,127,'motor.mesh      ×',19,500);
  box(516,97,1060,46,'#161d2e');text(544,127,'LivingRoom.mesh         ×',18,400,'#929ebd');
  text(338,169,'examples    ›    motor.mesh    ›    Relay132',16,400,'#a4b8da');
  box(312,426,1264,23,'#334462');
  svg+='<g font-family="Menlo,monospace" xml:space="preserve">';
  source.forEach((line,i)=>{
    const y=200+22.4*i;
    text(367,y,i+1,16,400,'#8293b7','end');
    const parts=line.trimStart().startsWith("#")?[line]:line.match(/"[^"]*"|[\d.]+(?:mm|deg)?|\w+|\s+|./g)??[];
    let offset=0;
    for(const word of parts) {
      const col=word.trimStart().startsWith("#")?'#8f9db8':word.startsWith('"')?'#b4e692':/^\d/.test(word)?'#ffb17a':
        /^(asset|include|true|false)$/.test(word)?'#ec88d3':/^\w/.test(word)?(line[offset+word.length]==='('?'#74d8fa':'#d7e5ff'):'#b3abf7';
      text(391+offset*10.48,y,word,17.4,400,col);
      if(word.trim())box(1453+offset*1.14,184+i*4,word.length*1.14,2,col);
      offset+=word.length;
    }
  });
  box(312,877,1264,112,'#1a2032');
  text(344,906,'PROBLEMS    OUTPUT    DEBUG CONSOLE    TERMINAL',15,500,'#b1c8ed');
  box(697,914,75,2,'#77caff');
  text(344,942,'meshwright  main  ›  ./mw check examples/motor.mesh --summary',17,400,'#b7d5ff');
  text(344,971,'✓ Relay132     3 levels of detail     0 failed fits',17,400,'#8de1ae');
  svg+='</g>';
  box(24,987,1552,25,'#2265b8',6);
  text(43,1005,'main       0 errors       0 warnings',14,500);
  text(1556,1005,'Ln 12, Col 5       Spaces  4       UTF-8       LF       Meshwright',14,500,'white','end');
  output('notebook',1600,1040,1.5);
}
notebook();

// Keep the workstation on Liberty. Both the navigator and the close-up come
// from the actual project geometry, with a fixed orthographic camera.
function workstation() {
  const ink='#242e38', muted='#627184', accent='#136d69';
  function preview(name,args,x,y,w) {
    const file='target/screen-'+name+'.png';
    run('./mw',['render','examples/statue-of-liberty.mesh',file,...args]);
    svg+=`<image x="${x}" y="${y}" width="${w}" height="${w}" xmlns:xlink="http://www.w3.org/1999/xlink" xlink:href="data:image/png;base64,${readFileSync(file).toString('base64')}"/>`;
  }
  box(0,0,2048,1152,gradient('wallpaper',['#18375a','#475e75','#91adba'],.5));
  svg+='<g xml:space="preserve">';
  text(32,23,'Arc     File     Edit     View     History     Bookmarks     Window     Help',16,600);
  status(1756,11);text(2016,23,'Wed 16 Dec   22:38',16,500,'white','end');
  box(14,42,2020,1094,'#1e2b3a',19);
  ['#ff5f5a','#ffbe38','#26ca4b'].forEach((c,i)=>circle(43+i*24,72,8,c));
  text(235,78,'‹     ›',26,400,'#cbd4df','end');
  box(29,106,223,45,'#374858',11);
  path('M59 133l6 6M44 126a8 8 0 1 1 16 0a8 8 0 1 1 -16 0','none','#cbd4df',2);
  text(77,135,'127.0.0.1',17,500,'#e1e9ee');
  const tabs=['Mail','Calendar','Drive','Notes','Music','Books','Photos','News'];
  const colors=['#68bbff','#fa6e65','#69cda6','#ffce63','#f97797','#bb89ff','#64ceec','#f2a872'];
  tabs.forEach((v,i)=>{
    const x=29+(i%4)*57,y=169+Math.floor(i/4)*53;
    box(x,y,52,47,'#324251',10);box(x+12,y+10,28,28,colors[i],7);
    text(x+26,y+30,v[0],17,700,'white','middle');
  });
  const projects=['Liberty','Studio Radio','Living Room','Relay132','Desk controls','Media devices'];
  text(35,329,'WORKSPACE',14,600,'#a2b3c9');
  projects.forEach((s,i)=>{
    const y=375+i*49;
    if(!i)box(29,y-29,223,44,'#4e677e',10);
    box(42,y-16,20,20,'#46afa2',5);text(52,y,'M',15,700,'white','middle');
    text(76,y,s,18,500);if(!i)text(222,y,'×',20);
  });
  text(44,682,'+   New tab',17,400,'#a4b7c8');
  box(30,1062,220,1,'#455369');text(39,1104,'Library',18,500);
  text(240,1104,'+',26,400,'white','end');
  box(267,51,1758,1076,'#f8fafc',12);
  box(282,64,43,43,accent,10);text(304,94,'M',27,700,'white','middle');
  text(341,94,'Meshwright',25,700,ink);text(518,94,'/    Liberty',23,500,muted);
  circle(1600,86,6,'#16ae82');text(1619,92,'Live',19,600,accent);
  text(1713,92,'Copy view',19,500,ink);box(1857,65,147,42,ink,9);
  text(1930,93,'Inspect',18,600,'white','middle');
  box(267,121,1758,1,'#d7e0e6');
  // Full-width film gate, with a floating orientation gizmo and scale ruler.
  svg+='<clipPath id="gate"><rect x="267" y="122" width="1362" height="940"/></clipPath><g clip-path="url(#gate)">';
  preview('crown',['--view','examples/views/screen-liberty.json'],267,1,1362);
  svg+='</g>';
  text(292,161,'Liberty    /    Crown detail',18,500,ink);
  text(292,191,'Orthographic',16,400,muted);
  path('M1530 210v-45M1530 210l45 14M1530 210l-28 25','none','#526472',3);
  for(const [x,y,c,label] of [[1530,165,'#239269','Y'],[1575,224,'#da5453','X'],[1502,235,'#4686cb','Z']]){
    circle(x,y,14,c);text(x,y+5,label,15,700,'white','middle');
  }
  box(1630,122,395,940,'#f4f7fa');
  text(1658,168,'Model overview',22,600,ink);
  preview('figure',['20','9','460','beauty'],1657,187,340);
  text(1658,575,'Liberty',24,600,ink);text(1658,610,'statue-of-liberty.mesh',18,400,muted);
  const props=[['Level of detail','LOD 0'],['Projection','Orthographic'],['Height','73.85 m'],['Material','Verdigris'],['Light rig','Studio']];
  props.forEach(([k,v],i)=>{
    const y=668+54*i;
    box(1658,y-32,337,1,'#d5dee6');text(1658,y,k,17,500,muted);text(1995,y,v,17,600,ink,'end');
  });
  ['#37685e','#67958b','#8b857c','#62574c','#be9449'].forEach((c,i)=>box(1658+i*70,937,58,50,c,9));
  box(267,1062,1758,1,'#cbd6df');
  box(290,1075,118,40,ink,10);text(349,1102,'Realtime',17,600,'white','middle');
  text(438,1101,'Design       Photography        Custom',18,500,muted);
  text(1999,1101,'Drag to orbit       Shift-drag to pan       Scroll to zoom',16,400,muted,'end');
  svg+='</g>';
  output('../setup/workstation',2048,1152,1.5);
}
workstation();
