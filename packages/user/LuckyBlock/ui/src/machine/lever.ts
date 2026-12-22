import {
    Group,
    LatheGeometry,
    Mesh,
    ShaderMaterial,
    SphereGeometry,
    Vector2,
} from "three";

// The backdrop is lit by warm sconces and a broad key over the left reel.
// Paint those reflections in view space so they travel across the rotating
// hardware without adding scene lights or fetching an environment map.
function finish(surface: string) {
    return new ShaderMaterial({
        vertexShader: `
            varying vec3 viewNormal;
            varying vec3 positionInRoom;
            void main() {
                viewNormal = normalMatrix * normal;
                positionInRoom = (modelMatrix * vec4(position, 1.)).xyz;
                gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.);
            }
        `,
        fragmentShader: `
            varying vec3 viewNormal;
            varying vec3 positionInRoom;
            float glow(float x, float width) {
                return exp(-x * x / (width * width));
            }
            void main() {
                vec3 n = normalize(viewNormal);
                vec3 r = reflect(vec3(0., 0., -1.), n);
                ${surface}
                float grain = fract(52.982 * fract(dot(gl_FragCoord.xy, vec2(.06711, .00584))));
                color += (grain - .5) * .022;
                gl_FragColor = sRGBTransferEOTF(vec4(clamp(color, 0., 1.), 1.));
                #include <colorspace_fragment>
            }
        `,
    });
}

function metal(gold: boolean) {
    return finish(`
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
}

function lacquer() {
    return finish(`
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
}

// Each pair is distance along the spindle and radius in cabinet pixels.
function turn(parent: Group, material: ShaderMaterial, profile: [number, number][]) {
    const points: Vector2[] = [];
    for (const [station, radius] of profile) {
        const previous = points.at(-1);
        // Keep the bevel normal from bleeding across the long cylindrical faces.
        if (previous && previous.x === radius && station - previous.y >= 3) {
            points.push(new Vector2(radius, previous.y + 1), new Vector2(radius, station - 1));
        }
        points.push(new Vector2(radius, station));
    }
    parent.add(new Mesh(new LatheGeometry(points, 64), material));
}

export function createLever() {
    const object = new Group();
    object.position.set(1342, 941 - 624, 16);
    const brass = metal(true);
    const chrome = metal(false);

    const hub = new Group();
    hub.rotation.z = -Math.PI / 2;
    object.add(hub);
    turn(hub, brass, [
        [-93, 0], [-93, 60], [-90, 64], [-84, 64], [-81, 61], [-80, 56],
        [-78, 58], [-71, 58], [-68, 55], [-67, 49], [-65, 49], [-62, 45],
        [-60, 37], [-57, 35], [-55, 35], [-55, 0],
    ]);
    turn(hub, chrome, [[-56, 33], [-52, 30], [-38, 30], [-33, 33]]);
    turn(hub, brass, [
        [-35, 0], [-35, 38], [-33, 43], [-28, 46], [-23, 46], [-21, 43],
        [-20, 42], [-18, 43], [18, 43], [20, 42], [21, 43], [23, 46],
        [28, 46], [32, 43], [34, 38], [34, 30], [37, 29], [39, 26], [40, 0],
    ]);

    const arm = new Group();
    object.add(arm);
    turn(arm, brass, [
        [34, 20], [41, 20], [45, 23], [49, 23], [52, 21], [53, 17],
        [56, 17], [57, 19], [61, 19], [63, 16], [69, 15], [70, 11],
    ]);
    turn(arm, chrome, [[68, 13], [259, 11]]);
    turn(arm, brass, [
        [246, 10], [247, 14], [251, 15], [254, 13], [256, 13], [258, 17],
        [264, 17], [269, 21], [271, 27], [275, 28], [278, 25], [280, 0],
    ]);

    const ball = new Mesh(new SphereGeometry(62, 64, 48), lacquer());
    ball.position.y = 335;
    arm.add(ball);

    function setPull(amount: number) {
        // A rigid arc around the hub. Invert the orthographic projection so
        // the centre of the grip stays under the pointer throughout the pull.
        const pull = Math.min(1, Math.max(0, amount));
        arm.rotation.x = Math.acos((332 - 448 * pull) / ball.position.y);
        ball.scale.setScalar(1 + .14 * Math.sin(arm.rotation.x));
    }
    setPull(0);
    return { object, setPull };
}
