// THE FILES THE CUTTER'S WALKS READ, made with the machine's own ffmpeg from its test pattern and a tone (nothing is
// fetched, nothing of anyone's is used). Each is the smallest that shows its case. WITHOUT ffmpeg (and, for
// test/cut.mjs, ffprobe) a walk says "FAILED TO RUN" and ends with 3: `need`.
//   node test/cut-fixtures.mjs <folder>
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const picture = (size = "640x360", rate = 30) => ["-f", "lavfi", "-i", `testsrc2=size=${size}:rate=${rate}`];
const tone = ["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000"];
const h264 = (...more) => ["-c:v", "libx264", "-profile:v", "main", "-pix_fmt", "yuv420p", "-preset", "veryfast", "-g", "30", ...more];
const aac = ["-c:a", "aac", "-b:a", "96k", "-ac", "2"];

/** name -> ffmpeg's arguments (the output's name is added). */
export const FILES = {
    // An ordinary file: H.264 with B-frames, AAC, a key frame each second; the index (`moov`) at the END, as cameras write it.
    "ok.mp4": [...picture(), ...tone, "-t", "12", ...h264("-bf", "2", "-b:v", "600k"), ...aac],
    // The same with the index at the front, as a site's download has it.
    "ok-front.mp4": [...picture(), ...tone, "-t", "12", ...h264("-bf", "2", "-b:v", "600k"), ...aac, "-movflags", "+faststart"],
    "silent.mp4": [...picture(), "-t", "6", ...h264("-b:v", "400k")],
    "sound-only.mp4": [...tone, "-t", "6", ...aac],
    // Held sideways, as a phone writes it: the pictures lie on their side and the file says to turn them.
    // (`@name`: a file made above. The pictures are copied as they are; only what the file says of them changes.)
    "rotated.mp4": ["-display_rotation", "90", "-i", "@ok.mp4", "-c", "copy"],
    // ... sideways the other way, and upside down.
    "turned-other.mp4": ["-display_rotation", "270", "-i", "@ok.mp4", "-c", "copy"],
    "turned-over.mp4": ["-display_rotation", "180", "-i", "@ok.mp4", "-c", "copy"],
    // Frames that are not evenly spaced (a phone in poor light, a screen recording).
    "uneven.mp4": [...picture(), ...tone, "-t", "9", ...h264("-b:v", "500k"), "-vf", "setpts='if(lt(N,90),PTS,PTS+(N-90)*0.01/TB)'", "-fps_mode", "vfr", ...aac],
    // The same pictures and sound in a QuickTime file, as an iPhone names its recordings.
    "phone.mov": ["-i", "@ok.mp4", "-c", "copy", "-f", "mov"],
    // Two sound tracks (a newer phone's second, spatial one): the first is kept.
    "two-sounds.mp4": ["-i", "@ok.mp4", "-map", "0:v", "-map", "0:a", "-map", "0:a", "-c", "copy"],
    // WHAT IS REFUSED.
    "two-pictures.mp4": ["-i", "@silent.mp4", "-map", "0:v", "-map", "0:v", "-c", "copy"],
    "hevc.mp4": [...picture(), ...tone, "-t", "4", "-c:v", "libx265", "-tag:v", "hvc1", "-pix_fmt", "yuv420p", "-preset", "ultrafast", ...aac],
    "vp9.mp4": [...picture(), ...tone, "-t", "4", "-c:v", "libvpx-vp9", "-b:v", "300k", "-deadline", "realtime", "-cpu-used", "8", ...aac],
    "high10.mp4": [...picture(), ...tone, "-t", "4", "-c:v", "libx264", "-profile:v", "high10", "-pix_fmt", "yuv420p10le", "-preset", "veryfast", ...aac],
    "opus.mp4": [...picture(), ...tone, "-t", "4", ...h264(), "-c:a", "libopus", "-b:a", "64k"],
    "mp3.mp4": [...picture(), ...tone, "-t", "4", ...h264(), "-c:a", "libmp3lame", "-b:a", "96k"],
    "fragmented.mp4": [...picture(), ...tone, "-t", "6", ...h264(), ...aac, "-movflags", "+frag_keyframe+empty_moov"],
    // One key frame in 70 seconds (and small enough for one block, so that it is the time that is refused).
    "long-gop.mp4": [...picture("320x180", 10), ...tone, "-t", "70", "-c:v", "libx264", "-profile:v", "main", "-pix_fmt", "yuv420p", "-preset", "veryfast", "-g", "100000", "-keyint_min", "100000", "-sc_threshold", "0", "-b:v", "30k", "-c:a", "aac", "-b:a", "24k", "-ac", "1"],
    // 16 Mbit/s with a key frame each second, as a phone's camera writes 1080p: two megabytes between key frames.
    "big-gop.mp4": ["-f", "lavfi", "-i", "testsrc2=size=1920x1080:rate=30,noise=alls=40:allf=t", ...tone, "-t", "3", ...h264("-b:v", "16M", "-maxrate", "16M", "-bufsize", "16M", "-x264-params", "nal-hrd=cbr"), ...aac],
};

/**
 * THE PROGRAMS A WALK NEEDS. On a machine without them the walk CANNOT RUN, and that is not the walk passing: it
 * says so in one line and ends with 3, having tested nothing.
 */
export const need = (...tools) => {
    const missing = tools.filter((tool) => spawnSync(tool, ["-version"], { stdio: "ignore" }).error);
    if (missing.length === 0) return;
    console.log(`FAILED TO RUN: this walk needs ${tools.join(" and ")} on the PATH, and ${missing.join(" and ")} ${missing.length === 1 ? "is" : "are"} not there. Nothing was tested.`);
    process.exit(3);
};

export const make = (folder) => {
    fs.mkdirSync(folder, { recursive: true });
    for (const [name, args] of Object.entries(FILES)) {
        const to = path.join(folder, name);
        if (fs.existsSync(to)) continue;
        need("ffmpeg");
        const ran = spawnSync("ffmpeg", ["-hide_banner", "-loglevel", "error", "-y", ...args.map((arg) => (arg.startsWith("@") ? path.join(folder, arg.slice(1)) : arg)), to], { encoding: "utf8" });
        if (ran.status !== 0) throw new Error(`ffmpeg could not make ${name}: ${ran.error?.message ?? ran.stderr}`);
    }
    return folder;
};

if (import.meta.url === `file://${process.argv[1]}`) {
    if (!process.argv[2]) throw new Error("usage: node test/cut-fixtures.mjs <folder>");
    const folder = make(process.argv[2]);
    for (const name of Object.keys(FILES)) console.log(`${name}: ${fs.statSync(path.join(folder, name)).size} bytes`);
}
