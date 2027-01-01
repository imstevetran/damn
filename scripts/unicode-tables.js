// Writes the three tables in core/src/std/unicode.dn from the Unicode data in this Node:
//   node scripts/unicode-tables.js tables.txt   (a line each: canonical, lookalikes, marks)
// JavaScript because Node is where the data comes from; the module itself is Damn.
// Entries: "<delta>[x<count>] <targets>" in base 36; a run of `count` code points, each one further on, whose last target also moves one on.
const b=(n)=>n.toString(36);
const canon=[],compat=[];
for(let c=0;c<0x110000;c++){if((c>=0xD800&&c<0xE000)||(c>=0xAC00&&c<=0xD7A3))continue;const s=String.fromCodePoint(c),d=s.normalize("NFD"),k=s.normalize("NFKD");if(d!==s)canon.push([c,[...d].map(x=>x.codePointAt(0)),s.normalize("NFC")===s]);if(k!==d)compat.push([c,[...k].map(x=>x.codePointAt(0))])}
function runs(list,flag){const out=[];let i=0,prev=0;while(i<list.length){const[c,t,f]=list[i];let n=1;
 if(t.length===1)while(i+n<list.length&&list[i+n][0]===c+n&&list[i+n][1].length===1&&list[i+n][1][0]===t[0]+n&&list[i+n][2]===f)n++;
 out.push((flag&&!f?"!":"")+b(c-prev)+(n>1?"*"+b(n):"")+":"+t.map(b).join("."));prev=c+n-1;i+=n}return out.join(",")}
const marks=[];for(let c=0x300;c<0x110000;c++){if(c>=0xD800&&c<0xE000)continue;const s=String.fromCodePoint(c);if(!/\p{M}/u.test(s)||s.normalize("NFD")!==s)continue;
 const swap=(x,y)=>("a"+x+y).normalize("NFD")!=="a"+x+y; if(swap(s,"\u0334")||swap("\u0345",s)||s==="\u0334"||s==="\u0345")marks.push(s)}
const less=(x,y)=>("a"+y+x).normalize("NFD")!=="a"+y+x;
marks.sort((x,y)=>less(x,y)?-1:less(y,x)?1:x.codePointAt(0)-y.codePointAt(0));
const classes=[];for(const m of marks){const g=classes[classes.length-1];if(g&&!less(g[0],m)&&!less(m,g[0]))g.push(m);else classes.push([m])}
const cl=classes.map(g=>{const cs=g.map(x=>x.codePointAt(0)).sort((a,b)=>a-b);const o=[];let p=0;for(let i=0;i<cs.length;){let n=1;while(cs[i+n]===cs[i]+n)n++;o.push(b(cs[i]-p)+(n>1?"*"+b(n):""));p=cs[i]+n-1;i+=n}return o.join(".")}).join(",");
console.error(marks.length,"marks",classes.length,"classes");
const text=[runs(canon,true),runs(compat),cl];console.error(text.map(t=>t.length));
require("fs").writeFileSync(process.argv[2],text.join("\n")+"\n");
