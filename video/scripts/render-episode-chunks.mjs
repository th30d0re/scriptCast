#!/usr/bin/env node
/**
 * Render a Stage episode one plan segment (scene) at a time, then join the chunks.
 *
 *   STAGE_EPISODE_DIR=<stage dir> node scripts/render-episode-chunks.mjs <plan.json> <outDir> \
 *     [--browser-executable <chrome>] [--only Scene,Scene] [--until-ms N] [--bundle <dir>] [--retries N] \
 *     [--workers N] [--gl <backend>]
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
 *
 * Parallelism is --workers separate render processes (default 4), each driving one Chrome tab
 * (--concurrency=1) on the GPU backend (--gl angle). Measured on YT02, 2026-11-26 to 12-01:
 *   - one Chrome at --concurrency=4 on angle drops elements at fractional opacity from some frames
 *     (the IATLatency keys blinked in 51 of 1061 frames; 143 of 154 scenes had blinks);
 *   - --gl swangle cures that but corrupts frames into a 3x3 repeat of the top-left of the scene
 *     (8790 frames across 94 scenes, worst in the map scenes), and is ~1.85x slower;
 *   - four separate --concurrency=1 angle processes rendered IATLatency, PapalTitle, TajfelCitation and
 *     WorkingDefinition with no dropouts and no tiling, and faster than either.
 * Chunks are joined in plan order regardless of which worker finished first.
 */
import {execFileSync, spawn} from 'node:child_process';
import {existsSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync} from 'node:fs';
import path from 'node:path';
import {fileURLToPath} from 'node:url';

const video = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const usage = 'Usage: render-episode-chunks.mjs <plan.json> <outDir> [--browser-executable p] [--only A,B] [--until-ms N] [--bundle dir] [--retries N] [--workers N] [--gl backend]';
const args = process.argv.slice(2);
const [planArg, outArg] = [args.shift(), args.shift()];
if (!planArg || !outArg) throw new Error(usage);
// Resolve against the caller's cwd: remotion runs with cwd=video/.
const planPath = path.resolve(planArg), outDir = path.resolve(outArg);
let browser, only, untilMs = Infinity, bundle, retries = 3, workers = 4, gl = 'angle';
while (args.length) {
  const a = args.shift();
  if (a === '--browser-executable') browser = args.shift();
  else if (a === '--only') only = new Set(args.shift().split(','));
  else if (a === '--until-ms') untilMs = Number(args.shift());
  else if (a === '--bundle') bundle = path.resolve(args.shift());
  else if (a === '--retries') retries = Math.max(1, Number(args.shift()));
  else if (a === '--workers') workers = Math.max(1, Number(args.shift()));
  else if (a === '--gl') gl = args.shift();
  else throw new Error(`Unknown argument: ${a}\n${usage}`);
}

const plan = JSON.parse(readFileSync(planPath, 'utf8'));
const fps = plan.fps ?? 30;
const frame = (ms) => Math.round(ms*fps/1000);
const segments = plan.segments.filter((s) => s.start_ms < untilMs);
const chunks = path.join(outDir, 'chunks'), logs = path.join(outDir, 'logs');
mkdirSync(chunks, {recursive: true});
mkdirSync(logs, {recursive: true});
for (const f of readdirSync(chunks)) if (f.endsWith('.part.mkv')) rmSync(path.join(chunks, f), {force: true});

if (!bundle) {
  bundle = path.join(outDir, 'bundle');
  rmSync(bundle, {recursive: true, force: true});
  console.log(`bundle -> ${bundle}`);
  execFileSync('npx', ['--no-install', 'remotion', 'bundle', 'src/stage/index.ts', `--out-dir=${bundle}`], {cwd: video, stdio: 'inherit'});
} else if (!existsSync(path.join(bundle, 'index.html'))) {
  throw new Error(`--bundle ${bundle} has no index.html; build it with \`remotion bundle src/stage/index.ts --out-dir=<dir>\``);
}

// Render output goes to logs/<chunk>.log so parallel workers do not interleave on the console.
const run = (argv, log) => new Promise((resolve) => {
  const child = spawn('npx', argv, {cwd: video, stdio: ['ignore', 'pipe', 'pipe']});
  const lines = [];
  const keep = (d) => { lines.push(d); };
  child.stdout.on('data', keep); child.stderr.on('data', keep);
  child.on('close', (code) => { writeFileSync(log, Buffer.concat(lines)); resolve(code); });
});

const jobs = segments.map((s, i) => {
  const name = `${String(i).padStart(2, '0')}-${s.scene}`;
  const file = path.join(chunks, `${name}.mkv`), part = path.join(chunks, `${name}.part.mkv`);
  if (only?.has(s.scene)) rmSync(file, {force: true});
  return {s, name, file, part};
});
const todo = jobs.filter((j) => {
  if (existsSync(j.file)) { console.log(`keep   ${j.name}.mkv`); return false; }
  return true;
});

const failed = [];
async function renderJob({s, name, file, part}) {
  const first = frame(s.start_ms), last = frame(s.end_ms) - 1;
  for (let attempt = 1; attempt <= retries; attempt++) {
    const t0 = Date.now();
    console.log(`render ${name}.mkv frames ${first}-${last}${attempt > 1 ? ` (attempt ${attempt}/${retries})` : ''}`);
    const code = await run(['--no-install', 'remotion', 'render', bundle, 'StageEpisode', part,
      `--props=${planPath}`, `--frames=${first}-${last}`, '--codec=h264-mkv', '--audio-codec=pcm-16', '--crf=18', '--timeout=240000',
      '--concurrency=1', `--gl=${gl}`, ...(browser ? [`--browser-executable=${browser}`] : [])], path.join(logs, `${name}.log`));
    if (code === 0 && existsSync(part)) {
      renameSync(part, file);
      console.log(`done   ${name}.mkv in ${Math.round((Date.now() - t0)/1000)}s`);
      return;
    }
    rmSync(part, {force: true});
    console.error(`failed ${name}.mkv (attempt ${attempt}/${retries}), exit ${code}; see logs/${name}.log`);
  }
  failed.push(name);
}

const queue = [...todo];
await Promise.all(Array.from({length: Math.min(workers, queue.length)}, async () => {
  while (queue.length) await renderJob(queue.shift());
}));

if (failed.length) {
  console.error(`not joined: ${failed.length} scene(s) failed after ${retries} attempts: ${failed.sort().join(', ')}`);
  process.exit(1);
}
// Join sample-exactly. The ffmpeg concat demuxer places each chunk at its millisecond-rounded MKV
// duration, and on YT02 (154 chunks) that left the soundtrack 44 ms late by the end. Instead the video
// is one h264 stream stamped at exactly `fps`, and each chunk's audio is cut or padded to exactly its
// own frame count (48000/fps samples per frame), so audio cannot drift against the picture.
const joinDir = path.join(outDir, 'join');
mkdirSync(joinDir, {recursive: true});
const h264 = path.join(joinDir, 'video.h264'), pcm = path.join(joinDir, 'audio.pcm');
writeFileSync(h264, ''); writeFileSync(pcm, '');
const big = {maxBuffer: 1 << 30};
const spf = 48000 / fps;
let total = 0;
for (const j of jobs) {
  const n = Number(execFileSync('ffprobe', ['-v', 'error', '-count_packets', '-select_streams', 'v:0', '-show_entries', 'stream=nb_read_packets', '-of', 'csv=p=0', j.file], {encoding: 'utf8'}).trim());
  writeFileSync(h264, execFileSync('ffmpeg', ['-v', 'error', '-i', j.file, '-map', '0:v', '-c', 'copy', '-bsf:v', 'h264_mp4toannexb', '-f', 'h264', '-'], big), {flag: 'a'});
  const audio = execFileSync('ffmpeg', ['-v', 'error', '-i', j.file, '-map', '0:a', '-ac', '2', '-ar', '48000', '-f', 's16le', '-'], big);
  const want = n * spf * 4, exact = Buffer.alloc(want);
  audio.copy(exact, 0, 0, Math.min(want, audio.length));
  writeFileSync(pcm, exact, {flag: 'a'});
  total += n;
}
const expected = frame(segments.at(-1).end_ms) - frame(segments[0].start_ms);
if (total !== expected) console.error(`warning: chunks hold ${total} frames, plan expects ${expected}`);
const out = path.join(outDir, 'episode.mp4');
execFileSync('ffmpeg', ['-loglevel', 'error', '-y', '-r', String(fps), '-i', h264, '-f', 's16le', '-ar', '48000', '-ac', '2', '-i', pcm,
  '-map', '0:v', '-map', '1:a', '-c:v', 'copy', '-c:a', 'aac', '-b:a', '320k', '-movflags', '+faststart', out], {stdio: 'inherit'});
rmSync(joinDir, {recursive: true, force: true});
console.log(`joined ${jobs.length} chunks (${total} frames) -> ${out}`);
