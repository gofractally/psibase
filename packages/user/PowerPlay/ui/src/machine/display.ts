import { createFallback } from "./fallback";
import { chain, move, turnX, workshop, type Matrix, type Shape } from "./gl";
import { createLever } from "./lever";
import symbols from "./symbols.webp";

// Artwork coordinates on the 1672 x 941 cabinet, measured from the top left.
const cell = 384;
// Where each symbol is in symbols.webp (1254 x 1254, nine cells of 418), in the order of `symbols`
// (miner/payline.ts): its own box, so each is drawn as large as its cell of the reel allows.
const atlas = [
    [43, 50, 370, 370], [433, 53, 374, 365], [824, 36, 394, 388],
    [38, 456, 342, 342], [421, 453, 405, 342], [840, 453, 377, 358],
    [11, 914, 423, 241], [445, 830, 357, 385], [909, 850, 284, 391],
];
const pitch = Math.PI * 2 / atlas.length;
const radius = 185 / pitch;

async function makeStrip() {
    const img = new Image();
    img.src = symbols;
    await img.decode();
    const strip = document.createElement("canvas");
    strip.width = cell;
    strip.height = cell * atlas.length;
    const pen = strip.getContext("2d")!;
    pen.shadowColor = "#4818006b";
    pen.shadowBlur = 7;
    pen.shadowOffsetY = 6;
    atlas.forEach(([x, y, w, h], i) => {
        const size = 342 / Math.max(w, h);
        const cy = ((1.5 * atlas.length - i) % atlas.length) * cell;
        pen.drawImage(img, x, y, w, h, (cell - w * size) / 2, cy - h * size / 2, w * size, h * size);
    });
    return strip;
}

// The whole cabinet, 1672 x 941, seen flat from the front. Depth only says
// which part of the lever hides which.
const camera: Matrix = [2 / 1672, 0, 0, 0, 0, 2 / 941, 0, 0, 0, 0, -1 / 1500, 0, -1, -1, 0, 1];

// A reel: the strip, 182 wide, bent into a drum, `uv` running once round it.
function drum(): Shape {
    const RINGS = 168;
    const position: number[] = [], uv: number[] = [], index: number[] = [];
    for (let i = 0; i <= RINGS; ++i) {
        const v = 1 - i / RINGS, theta = (v - 0.5) * 2 * Math.PI;
        for (const side of [0, 1]) {
            position.push(side * 182 - 91, radius * Math.sin(theta), radius * Math.cos(theta));
            uv.push(side, v);
        }
        if (i < RINGS) index.push(2 * i, 2 * i + 2, 2 * i + 1, 2 * i + 2, 2 * i + 3, 2 * i + 1);
    }
    return { position, uv, index };
}

const reelVertex = `
    uniform mat4 camera, model;
    layout(location = 0) in vec3 position;
    layout(location = 2) in vec2 uv;
    out vec2 tex;
    out float height;
    void main() {
        tex = uv;
        vec4 p = model * vec4(position, 1.);
        height = p.y - 490.;
        gl_Position = camera * p;
    }
`;

const reelFragment = `
    uniform sampler2D strip;
    uniform float speed;
    in vec2 tex;
    in float height;
    out vec4 ink;
    void main() {
        if (height > 124. || height < -129.) discard;
        // Average in premultiplied alpha so even fast-moving ornament
        // edges stay bright against the ivory reel under the glass.
        vec4 pixel = vec4(0.);
        for (int i = -5; i <= 5; ++i) {
            vec4 tap = texture(strip, tex + vec2(0., float(i)*speed*.005));
            pixel += vec4(tap.rgb * tap.a, tap.a);
        }
        pixel /= 11.;
        if (pixel.a < .001) discard;
        float edge = height / 128.;
        float shade = 1. - .44*edge*edge + .06*edge;
        vec3 color = pixel.rgb / pixel.a * shade;
        color += vec3(.047,.041,.03) * exp(-pow(abs(edge-.32)*4.,2.));
        // Nothing lies behind a reel on this canvas, so it is written as it
        // is to be shown: colour already scaled by its cover.
        ink = vec4(color * pixel.a, pixel.a);
    }
`;

type Picture = [positions: number[], speeds: number[], pull: number];

function makeWebGL(canvas: HTMLCanvasElement, gl: WebGL2RenderingContext, strip: HTMLCanvasElement) {
    function build() {
        const kit = workshop(gl);
        // The lever's parts stand in front of one another, and a reel's far
        // half is not to show through its near half.
        gl.enable(gl.DEPTH_TEST);
        gl.enable(gl.CULL_FACE);
        const lever = createLever(kit, camera);
        const reel = kit.program(reelVertex, reelFragment);
        reel.use();
        reel.matrix("camera", camera);
        const turn = kit.shape(drum());
        kit.strip(strip);
        return {
            paint(positions: number[], speeds: number[], pull: number) {
                gl.viewport(0, 0, canvas.width, canvas.height);
                gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
                lever(pull);
                reel.use();
                [633, 832, 1030].forEach((x, i) => {
                    reel.matrix("model", chain(move(x, 490, 0), turnX(positions[i] * pitch)));
                    reel.number("speed", speeds[i]);
                    turn();
                });
            },
            free: kit.free,
        };
    }

    let scene = build();
    let shown: Picture | null = null;
    // A context that comes back after it was lost has kept nothing it was given.
    const again = () => {
        scene = build();
        if (shown) scene.paint(...shown);
    };
    canvas.addEventListener("webglcontextrestored", again);
    return {
        draw(...picture: Picture) {
            shown = picture;
            scene.paint(...picture);
        },
        dispose() {
            canvas.removeEventListener("webglcontextrestored", again);
            scene.free();
        },
    };
}

export async function createDisplay(canvas: HTMLCanvasElement) {
    const strip = await makeStrip();
    const context = canvas.getContext("webgl2", { alpha: true, antialias: true });
    return context ? makeWebGL(canvas, context, strip) : createFallback(canvas, strip);
}
