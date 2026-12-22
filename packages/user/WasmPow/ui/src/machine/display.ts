import {
    CanvasTexture, Mesh, OrthographicCamera, PlaneGeometry, RepeatWrapping,
    Scene, ShaderMaterial, WebGLRenderer,
} from "three";

import { createFallback } from "./fallback";
import { createLever } from "./lever";
import symbols from "./symbols.webp";

// Artwork coordinates on the 1672 x 941 cabinet, measured from the top left.
const cell = 384;
const atlas = [
    [43, 50, 370, 370], [433, 53, 374, 365], [824, 36, 394, 388],
    [45, 442, 363, 377], [421, 453, 405, 342], [840, 453, 377, 358],
    [11, 914, 423, 241], [445, 830, 357, 385], [822, 830, 398, 397],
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

function drum(texture: CanvasTexture) {
    const geometry = new PlaneGeometry(182, 1, 1, 168);
    const { position, uv } = geometry.attributes;
    for (let i = 0; i < position.count; ++i) {
        const theta = (uv.getY(i) - 0.5) * 2 * Math.PI;
        position.setXYZ(i, position.getX(i), radius * Math.sin(theta), radius * Math.cos(theta));
    }
    const material = new ShaderMaterial({
        transparent: true,
        uniforms: { strip: { value: texture }, speed: { value: 0 } },
        vertexShader: `
            varying vec2 tex;
            varying float height;
            void main() {
                tex = uv;
                vec4 p = modelMatrix * vec4(position, 1.);
                height = p.y - 490.;
                gl_Position = projectionMatrix * viewMatrix * p;
            }`,
        fragmentShader: `
            uniform sampler2D strip;
            uniform float speed;
            varying vec2 tex;
            varying float height;
            void main() {
                if (height > 124. || height < -129.) discard;
                // Average in premultiplied alpha so even fast-moving ornament
                // edges stay bright against the ivory reel under the glass.
                vec4 pixel = vec4(0.);
                for (int i = -5; i <= 5; ++i) {
                    vec4 tap = texture2D(strip, tex + vec2(0., float(i)*speed*.005));
                    pixel += vec4(tap.rgb * tap.a, tap.a);
                }
                pixel /= 11.;
                if (pixel.a < .001) discard;
                float edge = height / 128.;
                float shade = 1. - .44*edge*edge + .06*edge;
                vec3 color = pixel.rgb / pixel.a * shade;
                color += vec3(.047,.041,.03) * exp(-pow(abs(edge-.32)*4.,2.));
                gl_FragColor = vec4(color, pixel.a);
            }`,
    });
    return new Mesh(geometry, material);
}

function makeWebGL(canvas: HTMLCanvasElement, context: WebGL2RenderingContext, strip: HTMLCanvasElement) {
    const renderer = new WebGLRenderer({ canvas, context, alpha: true, antialias: true });
    const scene = new Scene();
    const camera = new OrthographicCamera(0, 1672, 941, 0, 1, 3000);
    camera.position.z = 1500;
    const lever = createLever();
    scene.add(lever.object);
    const texture = new CanvasTexture(strip);
    texture.wrapT = RepeatWrapping;
    const reels = [633, 832, 1030].map((x) => {
        const mesh = drum(texture);
        mesh.position.set(x, 490, 0);
        scene.add(mesh);
        return mesh;
    });
    return {
        draw(positions: number[], speeds: number[], pull: number) {
            renderer.setViewport(0, 0, canvas.width, canvas.height);
            lever.setPull(pull);
            reels.forEach((mesh, i) => {
                mesh.rotation.x = positions[i] * pitch;
                mesh.material.uniforms.speed.value = speeds[i];
            });
            renderer.render(scene, camera);
        },
        dispose() {
            texture.dispose();
            scene.traverse((obj) => {
                if (obj instanceof Mesh) {
                    obj.geometry.dispose();
                    obj.material.dispose();
                }
            });
            renderer.dispose();
        },
    };
}

export async function createDisplay(canvas: HTMLCanvasElement) {
    const strip = await makeStrip();
    const context = canvas.getContext("webgl2", { alpha: true, antialias: true });
    return context ? makeWebGL(canvas, context, strip) : createFallback(canvas, strip);
}
