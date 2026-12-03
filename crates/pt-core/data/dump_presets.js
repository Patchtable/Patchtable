global.window = {}; global.tr = (s) => s;
const fs = require('fs');
const src = fs.readFileSync(process.argv[3] || 'js/presets.js', 'utf8');
new Function(src)();
const VR = window.VR;
const out = { gallery: VR.GALLERY, presets: VR.PRESETS };
fs.writeFileSync(process.argv[2], JSON.stringify(out, null, 1));
