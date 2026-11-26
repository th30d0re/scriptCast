#!/usr/bin/env node
/**
 * Render a Stage episode one plan segment (scene) at a time, then join the chunks.
 *
 *   STAGE_EPISODE_DIR=<stage dir> node scripts/render-episode-chunks.mjs <plan.json> <outDir> \
 *     [--browser-executable <chrome>] [--only Scene,Scene] [--until-ms N] [--bundle <dir>] [--retries N]
 *
 * The episode is bundled once into <outDir>/bundle and every scene renders from that bundle.
 * Rendering each scene from src/ re-bundled the project and copied the whole public dir per scene,
 * and on 2026-11-26 that left a page stuck mid-seek (EntryOpen frame 3165, every attempt) while the
 * same frame rendered fine from a prebuilt bundle. Pass --bundle <dir> to reuse a bundle you built
 * with `remotion bundle`; without it the bundle is rebuilt on every run, so scene edits are picked up.
 *
 * Each segment renders to <outDir>/chunks/NN-<Scene>.part.mkv and is renamed to NN-<Scene>.mkv only
 * when the render succeeds, so a crash never leaves a partial chunk that a later run would keep.
 * A failed scene is retried (default 3 attempts); scenes that still fail are listed at the end and
 * the join is skipped. h264 + PCM audio, so joins have no AAC priming gaps. Existing chunks are kept:
 * to redo a scene after a fix, delete its chunk (or pass --only) and run again. The joined result
 * is <outDir>/episode.mp4.
 */
import {execFileSync} from 'node:child_process';
import {existsSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync} from 'node:fs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';

const video = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const usage = 'Usage: render-episode-chunks.mjs <plan.json> <outDir> [--browser-executable p] [--only A,B] [--until-ms N] [--bundle dir] [--retries N]';
const args = process.argv.slice(2);
const [planArg, outArg] = [args.shift(), args.shift()];
if (!planArg || !outArg) throw new Error(usage);
// Resolve against the caller's cwd: remotion runs with cwd=video/.
const planPath = path.resolve(planArg), outDir = path.resolve(outArg);
let browser, only, untilMs = Infinity, bundle, retries = 3;
while (args.length) {
  const a = args.shift();
  if (a === '--browser-executable') browser = args.shift();
  else if (a === '--only') only = new Set(args.shift().split(','));
  else if (a === '--until-ms') untilMs = Number(args.shift());
  else if (a === '--bundle') bundle = path.resolve(args.shift());
  else if (a === '--retries') retries = Math.max(1, Number(args.shift()));
  else throw new Error(`Unknown argument: ${a}\n${usage}`);
}

const plan = JSON.parse(readFileSync(planPath, 'utf8'));
const fps = plan.fps ?? 30;
const frame = (ms) => Math.round(ms*fps/1000);
const segments = plan.segments.filter((s) => s.start_ms < untilMs);
const chunks = path.join(outDir, 'chunks');
mkdirSync(chunks, {recursive: true});
for (const f of readdirSync(chunks)) if (f.endsWith('.part.mkv')) rmSync(path.join(chunks, f), {force: true});

if (!bundle) {
  bundle = path.join(outDir, 'bundle');
  rmSync(bundle, {recursive: true, force: true});
  console.log(`bundle -> ${bundle}`);
  execFileSync('npx', ['--no-install', 'remotion', 'bundle', 'src/stage/index.ts', `--out-dir=${bundle}`], {cwd: video, stdio: 'inherit'});
} else if (!existsSync(path.join(bundle, 'index.html'))) {
  throw new Error(`--bundle ${bundle} has no index.html; build it with \`remotion bundle src/stage/index.ts --out-dir=<dir>\``);
}

const failed = [];
const files = segments.map((s, i) => {
  const name = `${String(i).padStart(2, '0')}-${s.scene}`;
  const file = path.join(chunks, `${name}.mkv`), part = path.join(chunks, `${name}.part.mkv`);
  if (only?.has(s.scene)) rmSync(file, {force: true});
  if (existsSync(file)) { console.log(`keep   ${name}.mkv`); return file; }
  const first = frame(s.start_ms), last = frame(s.end_ms) - 1;
  for (let attempt = 1; attempt <= retries; attempt++) {
    console.log(`render ${name}.mkv frames ${first}-${last}${attempt > 1 ? ` (attempt ${attempt}/${retries})` : ''}`);
    try {
      execFileSync('npx', ['--no-install', 'remotion', 'render', bundle, 'StageEpisode', part,
        `--props=${planPath}`, `--frames=${first}-${last}`, '--codec=h264-mkv', '--audio-codec=pcm-16', '--crf=18', '--timeout=120000', '--concurrency=4',
        ...(browser ? [`--browser-executable=${browser}`] : [])], {cwd: video, stdio: 'inherit'});
      renameSync(part, file);
      return file;
    } catch (error) {
      rmSync(part, {force: true});
      console.error(`failed ${name}.mkv (attempt ${attempt}/${retries}): ${error.message.split('\n')[0]}`);
    }
  }
  failed.push(name);
  return null;
});

if (failed.length) {
  console.error(`not joined: ${failed.length} scene(s) failed after ${retries} attempts: ${failed.join(', ')}`);
  process.exit(1);
}
const list = path.join(outDir, 'chunks.txt');
writeFileSync(list, files.map((f) => `file '${f.replace(/'/g, "'\\''")}'`).join('\n') + '\n');
const out = path.join(outDir, 'episode.mp4');
execFileSync('ffmpeg', ['-loglevel', 'error', '-y', '-f', 'concat', '-safe', '0', '-i', list,
  '-c:v', 'copy', '-c:a', 'aac', '-b:a', '320k', '-movflags', '+faststart', out], {stdio: 'inherit'});
console.log(`joined ${files.length} chunks -> ${out}`);
