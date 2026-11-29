// Wrap the generated PNG in a Windows ICO container (PNG-in-ICO is valid on Vista+).
import fs from "node:fs";

const png = fs.readFileSync("icons/icon.png");
const header = Buffer.alloc(6 + 16);
header.writeUInt16LE(0, 0); // reserved
header.writeUInt16LE(1, 2); // type: icon
header.writeUInt16LE(1, 4); // count
header.writeUInt8(0, 6); // width 0 => 256+ (our 512 stays encoded in the PNG)
header.writeUInt8(0, 7); // height 0 => 256+
header.writeUInt8(0, 8); // colors
header.writeUInt8(0, 9); // reserved
header.writeUInt16LE(1, 10); // planes
header.writeUInt16LE(32, 12); // bpp
header.writeUInt32LE(png.length, 14); // resource size
header.writeUInt32LE(0, 18); // offset (relative to file start? entries use offset from file start)
header.writeUInt32LE(6 + 16, 18);
fs.writeFileSync("icons/icon.ico", Buffer.concat([header, png]));
console.log("icons/icon.ico", 6 + 16 + png.length, "bytes");
