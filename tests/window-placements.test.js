'use strict';
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const assert = require('node:assert/strict');
const test = require('node:test');
const main = fs.readFileSync(path.join(__dirname,'../desktop/main.js'),'utf8');
function originalSizes() {
  const scope = {};
  const code = ['WINDOWED_ASPECT','WINDOWED_SCALE','WINDOWED_MARGIN','MIN_WINDOWED_WIDTH','MIN_WINDOWED_HEIGHT']
    .map(k => main.match(new RegExp('const '+k+' = [^;]+;'))[0]);
  for (const fn of ['getDisplayArea','isPortraitDisplayArea','getAdaptiveWindowMinimumSize','getWindowedBounds']) {
    const start = main.indexOf('function '+fn+'(');
    code.push(main.slice(start,main.indexOf('\n}',start)+2));
  }
  vm.runInNewContext(code.join('\n'),scope);
  const rows=[];
  for (const [sw,sh] of [[1920,1080],[2560,1440],[1366,768],[1536,864],[1280,720],[1024,600],[800,600],
     [1080,1920],[720,1280],[576,1024],[900,1100],[3840,1080],[1440,900],[3440,1440],[1080,2160]]) {
    for(const [aw,ah] of [[sw,sh],[sw,sh-48],[sw-56,sh]]) {
      const display = {bounds:{width:sw,height:sh}, workArea:{width:aw,height:ah,x:0,y:0}};
      const m = scope.getAdaptiveWindowMinimumSize(display);
      const {width,height,x,y} = scope.getWindowedBounds(null,display);
      rows.push([sw,sh,aw,ah,m.width,m.height,width,height,x,y]);
    }
  }
  return rows;
}
if (process.argv.includes('--generate')) {
  fs.writeFileSync(path.join(__dirname,'window-placements.json'),'[\n'+originalSizes().map(row=>'  '+JSON.stringify(row)).join(',\n')+'\n]\n');
} else {
  test('shared Rust window fixtures equal the original Electron sizing functions', () => {
    assert.deepEqual(originalSizes(), require('./window-placements.json'));
  });
}
