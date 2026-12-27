// Writes widths.json: advance width of every character we use, per font and weight.
import { writeFileSync } from 'node:fs';
import { open } from './browser.mjs';
const b = await open();
const chars = [...new Set([...Array.from({ length: 95 }, (_, i) => String.fromCharCode(32 + i)), ...Array.from({ length: 95 }, (_, i) => String.fromCharCode(0xa1 + i)), ...'…–—“”‘’‹›↗·€œŒ'])].join('');
const out = await b.run(`(()=>{const c=document.createElement('canvas').getContext('2d'),o={};for(const [k,f,ws] of [['b','Barlow',[400,500,600,700]],['c','Barlow Condensed',[500,600,700]],['r','Racing Sans One',[400]]])for(const w of ws){c.font=w+' 1000px "'+f+'"';o[k+w]=Object.fromEntries([...${JSON.stringify(chars)}].map(ch=>[ch,Math.round(c.measureText(ch).width)/1000]));}return o})()`);
writeFileSync(new URL('./widths.json', import.meta.url), JSON.stringify(out)); console.log(Object.keys(out), out.b500.a, out.c700['2'], out.r400.O); await b.close(); process.exit(0);
