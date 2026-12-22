import { chain, grow, move, turnX, turnZ, type Matrix, type Shape, type Workshop } from "./gl";

const vertex = `
    uniform mat4 camera, model;
    layout(location = 0) in vec3 position;
    layout(location = 1) in vec3 normal;
    out vec3 viewNormal;
    out vec3 positionInRoom;
    void main() {
        // The camera looks straight on, and a part is only moved, turned and
        // evenly scaled: its own matrix turns its normals as well.
        viewNormal = mat3(model) * normal;
        vec4 p = model * vec4(position, 1.);
        positionInRoom = p.xyz;
        gl_Position = camera * p;
    }
`;

// The backdrop is lit by warm sconces and a broad key over the left reel.
// Paint those reflections in view space so they travel across the rotating
// hardware without adding scene lights or fetching an environment map.
const finish = (surface: string) => `
    in vec3 viewNormal;
    in vec3 positionInRoom;
    out vec4 ink;
    float glow(float x, float width) {
        return exp(-x * x / (width * width));
    }
    void main() {
        vec3 n = normalize(viewNormal);
        vec3 r = reflect(vec3(0., 0., -1.), n);
        ${surface}
        float grain = fract(52.982 * fract(dot(gl_FragCoord.xy, vec2(.06711, .00584))));
        color += (grain - .5) * .022;
        ink = vec4(clamp(color, 0., 1.), 1.);
    }
`;

const metal = (gold: boolean) => finish(`
    float s = n.x - n.y;
    float side = smoothstep(-.95, -.3, r.x);
    vec3 shadow = ${gold ? "vec3(.17,.068,.018)" : "vec3(.033,.072,.068)"};
    vec3 mid = ${gold ? "vec3(.92,.58,.19)" : "vec3(.85,.82,.74)"};
    vec3 light = ${gold ? "vec3(1.,.88,.52)" : "vec3(.92,.98,1.)"};
    float reflected = .16 + .18 * side + .64 * glow(s+.55,.32)
        + .32 * glow(s-.56,.17) - .36 * glow(s-.23,.22);
    vec3 color = mix(shadow, mid, reflected);
    color += light * (.68 * glow(s+.42,.11) + .55 * glow(s+.8,.044)
        + .68 * glow(s-.57,.058) + .28 * glow(s+.04,.026));
    color += vec3(.78,.53,.20) * (glow(s-.89,.05) + .6 * glow(n.z,.23));
    float bounce = .94 + .13 * sin(positionInRoom.y * .025 + positionInRoom.x * .063);
    float hub = 1. - smoothstep(60.,80.,length(positionInRoom.yz-vec2(317.,16.)));
    float streak = .48 * glow(positionInRoom.x-1337.,6.) + .22 * glow(positionInRoom.x-1356.,3.);
    color *= bounce * (1. + hub * (streak + .24*n.y - .12));
    color += hub * light * (.36 * glow(s+.42,.038) + .3 * glow(s-.57,.024));
`);

const lacquer = finish(`
    // Ruby resin, deep at the rim with transmitted light at the bottom.
    float key = max(0., dot(n, vec3(-.42,.65,.63)));
    float ember = glow(length(n.xy - vec2(.25,-.72)),.42);
    vec3 color = vec3(.11,.004,.018) + vec3(.93,.059,.021) * pow(key,.96)
        + vec3(.68,.022,.008) * ember;
    color += vec3(.34,.012,.001) * glow(n.z-.29,.12);
    float descent = (649. - positionInRoom.y) / 448.;
    vec3 window = normalize(vec3(-.54 + .00046*positionInRoom.z,.72 + .42*descent,.43));
    float spot = length(r - window);
    color += vec3(.52,.29,.20) * glow(spot,.44);
    color += vec3(1.,.98,.87) * (1. - smoothstep(.12,.21,spot));
    vec3 lamp = normalize(window + vec3(.36,.13,.04));
    color += vec3(1.,.88,.52) * glow(length(r-lamp),.086);
    color += vec3(.49,.23,.08) * glow(r.x-.97,.048) * glow(r.y-.08,.38);
    color += vec3(.84,.63,.34) * glow(r.z+.23,.08) * glow(r.y-.08,.28) * max(0.,r.x);
    color += vec3(.6,.18,.07) * glow(r.z+.14,.06) * glow(r.y-.24,.59) * max(0.,-r.x);
    color += vec3(.93,.46,.15) * glow(n.z-.21,.051) * glow(n.y-.15,.71);
    color += vec3(.9,.54,.26) * glow(length(n.xy - vec2(-.83,.33)),.068);
`);

const TURN = 64;

// A profile turned about the spindle, which is the shape's own y axis. Each
// pair is distance along the spindle and radius in cabinet pixels.
function turned(profile: [number, number][]): Shape {
    const points: [number, number][] = [];
    for (const [station, radius] of profile) {
        const previous = points.at(-1);
        // Keep the bevel normal from bleeding across the long cylindrical faces.
        if (previous && previous[1] === radius && station - previous[0] >= 3) {
            points.push([previous[0] + 1, radius], [station - 1, radius]);
        }
        points.push([station, radius]);
    }
    // The way each stretch of the profile faces: outward, and along the spindle.
    const faces = points.slice(1).map(([station, radius], i) => [station - points[i][0], points[i][1] - radius]);
    const position: number[] = [], normal: number[] = [], index: number[] = [];
    for (let step = 0; step <= TURN; ++step) {
        const angle = step / TURN * 2 * Math.PI, sin = Math.sin(angle), cos = Math.cos(angle);
        points.forEach(([station, radius], j) => {
            // A ring faces between the two stretches it joins.
            let [out, along] = faces[Math.min(j, faces.length - 1)];
            if (j > 0 && j < faces.length) {
                out += faces[j - 1][0];
                along += faces[j - 1][1];
            }
            // The last ring's direction is left as long as its stretch, where the
            // others are of length 1: three.js, which first drew these parts, left
            // it so, and the streaks of the chrome rod were tuned on that.
            const length = j < faces.length ? Math.hypot(out, along) : 1;
            position.push(radius * sin, station, radius * cos);
            normal.push(out / length * sin, along / length, out / length * cos);
        });
    }
    for (let step = 0; step < TURN; ++step) {
        for (let j = 0; j < points.length - 1; ++j) {
            const a = j + step * points.length, b = a + points.length;
            index.push(a, b, a + 1, b + 1, a + 1, b);
        }
    }
    return { position, normal, index };
}

function ball(radius: number): Shape {
    const ROWS = 48;
    const position: number[] = [], normal: number[] = [], index: number[] = [];
    for (let row = 0; row <= ROWS; ++row) {
        const down = row / ROWS * Math.PI;
        for (let step = 0; step <= TURN; ++step) {
            const around = step / TURN * 2 * Math.PI;
            const n = [-Math.cos(around) * Math.sin(down), Math.cos(down), Math.sin(around) * Math.sin(down)];
            normal.push(...n);
            position.push(...n.map((v) => v * radius));
        }
    }
    for (let row = 0; row < ROWS; ++row) {
        for (let step = 0; step < TURN; ++step) {
            const b = row * (TURN + 1) + step, c = b + TURN + 1;
            index.push(b + 1, b, c + 1, b, c, c + 1);
        }
    }
    return { position, normal, index };
}

/** The lever at the cabinet's right. What it returns draws it, pulled by `amount` from 0 to 1. */
export function createLever(kit: Workshop, camera: Matrix) {
    const brass = kit.program(vertex, metal(true));
    const chrome = kit.program(vertex, metal(false));
    const ruby = kit.program(vertex, lacquer);
    for (const program of [brass, chrome, ruby]) {
        program.use();
        program.matrix("camera", camera);
    }

    const pivot = move(1342, 941 - 624, 16);
    const hub = chain(pivot, turnZ(-Math.PI / 2));
    const GRIP = 335;
    const fixed = [
        [brass, kit.shape(turned([
            [-93, 0], [-93, 60], [-90, 64], [-84, 64], [-81, 61], [-80, 56],
            [-78, 58], [-71, 58], [-68, 55], [-67, 49], [-65, 49], [-62, 45],
            [-60, 37], [-57, 35], [-55, 35], [-55, 0],
        ]))],
        [chrome, kit.shape(turned([[-56, 33], [-52, 30], [-38, 30], [-33, 33]]))],
        [brass, kit.shape(turned([
            [-35, 0], [-35, 38], [-33, 43], [-28, 46], [-23, 46], [-21, 43],
            [-20, 42], [-18, 43], [18, 43], [20, 42], [21, 43], [23, 46],
            [28, 46], [32, 43], [34, 38], [34, 30], [37, 29], [39, 26], [40, 0],
        ]))],
    ] as const;
    const swung = [
        [brass, kit.shape(turned([
            [34, 20], [41, 20], [45, 23], [49, 23], [52, 21], [53, 17],
            [56, 17], [57, 19], [61, 19], [63, 16], [69, 15], [70, 11],
        ]))],
        [chrome, kit.shape(turned([[68, 13], [259, 11]]))],
        [brass, kit.shape(turned([
            [246, 10], [247, 14], [251, 15], [254, 13], [256, 13], [258, 17],
            [264, 17], [269, 21], [271, 27], [275, 28], [278, 25], [280, 0],
        ]))],
    ] as const;
    const grip = kit.shape(ball(62));

    return (amount: number) => {
        // A rigid arc around the hub. Invert the orthographic projection so
        // the centre of the grip stays under the pointer throughout the pull.
        const pull = Math.min(1, Math.max(0, amount));
        const angle = Math.acos((332 - 448 * pull) / GRIP);
        const arm = chain(pivot, turnX(angle));
        for (const [parts, model] of [[fixed, hub], [swung, arm]] as const) {
            for (const [program, draw] of parts) {
                program.use();
                program.matrix("model", model);
                draw();
            }
        }
        ruby.use();
        ruby.matrix("model", chain(arm, move(0, GRIP, 0), grow(1 + .14 * Math.sin(angle))));
        grip();
    };
}
