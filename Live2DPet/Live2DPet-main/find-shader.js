var fs = require('fs');
var dir = 'D:\\Live2DPet-main\\libs';
function search(d) {
  var files = fs.readdirSync(d);
  files.forEach(function(f) {
    var p = d + '\\' + f;
    try {
      var st = fs.statSync(p);
      if (st.isDirectory()) {
        search(p);
      } else if (f.endsWith('.js')) {
        var c = fs.readFileSync(p, 'utf8');
        if (c.indexOf('checkMaxIf') > -1 || c.indexOf('MaxIfSt') > -1) {
          console.log('FOUND: ' + p);
          // Show context
          var idx = c.indexOf('checkMaxIf');
          if (idx > -1) console.log(c.substring(idx - 80, idx + 150));
        }
      }
    } catch(e) {}
  });
}
search(dir);
