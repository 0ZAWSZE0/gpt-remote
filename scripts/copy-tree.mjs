import fs from "node:fs";
import path from "node:path";

const [source, destination] = process.argv.slice(2);
if (!source || !destination) {
  throw new Error("usage: node scripts/copy-tree.mjs <source> <destination>");
}

const sourceRoot = path.resolve(source);
const destinationRoot = path.resolve(destination);
const activeLinks = new Set();

function copyNode(sourcePath, destinationPath) {
  const stat = fs.lstatSync(sourcePath);
  if (stat.isSymbolicLink()) {
    const realPath = fs.realpathSync(sourcePath);
    if (activeLinks.has(realPath)) {
      throw new Error(`symbolic-link cycle while copying ${sourcePath}`);
    }
    activeLinks.add(realPath);
    try {
      copyNode(realPath, destinationPath);
    } finally {
      activeLinks.delete(realPath);
    }
    return;
  }
  if (stat.isDirectory()) {
    fs.mkdirSync(destinationPath, { recursive: true });
    for (const entry of fs.readdirSync(sourcePath)) {
      copyNode(path.join(sourcePath, entry), path.join(destinationPath, entry));
    }
    return;
  }
  if (!stat.isFile()) {
    throw new Error(`unsupported file type while copying ${sourcePath}`);
  }
  fs.mkdirSync(path.dirname(destinationPath), { recursive: true });
  fs.copyFileSync(sourcePath, destinationPath);
}

if (!fs.existsSync(sourceRoot)) {
  throw new Error(`copy source does not exist: ${sourceRoot}`);
}
copyNode(sourceRoot, destinationRoot);
console.log(`COPIED ${sourceRoot} -> ${destinationRoot}`);
