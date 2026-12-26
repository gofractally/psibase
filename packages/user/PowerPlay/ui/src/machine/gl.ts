// The little of WebGL2 that the cabinet's moving parts need: shader programs,
// shapes held in buffers, and 4 x 4 matrices (sixteen numbers, column by
// column, as WebGL reads them).

export type Matrix = number[];

export type Shape = {
    position: number[];
    normal?: number[];
    uv?: number[];
    index: number[];
};

export const move = (x: number, y: number, z: number): Matrix =>
    [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, y, z, 1];

export const grow = (k: number): Matrix =>
    [k, 0, 0, 0, 0, k, 0, 0, 0, 0, k, 0, 0, 0, 0, 1];

export function turnX(angle: number): Matrix {
    const c = Math.cos(angle), s = Math.sin(angle);
    return [1, 0, 0, 0, 0, c, s, 0, 0, -s, c, 0, 0, 0, 0, 1];
}

export function turnZ(angle: number): Matrix {
    const c = Math.cos(angle), s = Math.sin(angle);
    return [c, s, 0, 0, -s, c, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
}

/** The matrices as one: a point goes through the last one named first. */
export function chain(first: Matrix, ...rest: Matrix[]): Matrix {
    return rest.reduce((a, b) => {
        const out = new Array<number>(16);
        for (let column = 0; column < 4; ++column) {
            for (let row = 0; row < 4; ++row) {
                let sum = 0;
                for (let k = 0; k < 4; ++k) sum += a[k * 4 + row] * b[column * 4 + k];
                out[column * 4 + row] = sum;
            }
        }
        return out;
    }, first);
}

/**
 * Makes programs, shapes and textures in one context and remembers them, so
 * that `free` gives back everything it made.
 */
export function workshop(gl: WebGL2RenderingContext) {
    const made: (() => void)[] = [];

    return {
        /** A program from the two shaders' bodies. Positions are in slot 0, normals in 1, uv in 2. */
        program(vertex: string, fragment: string) {
            const program = gl.createProgram()!;
            made.push(() => gl.deleteProgram(program));
            for (const [kind, body] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]] as const) {
                const shader = gl.createShader(kind)!;
                gl.shaderSource(shader, "#version 300 es\nprecision highp float;\n" + body);
                gl.compileShader(shader);
                gl.attachShader(program, shader);
                gl.deleteShader(shader);
            }
            gl.linkProgram(program);
            if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
                throw new Error("The machine's display could not be prepared.");
            }
            const places = new Map<string, WebGLUniformLocation | null>();
            const place = (name: string) => {
                if (!places.has(name)) places.set(name, gl.getUniformLocation(program, name));
                return places.get(name)!;
            };
            return {
                use: () => gl.useProgram(program),
                matrix: (name: string, value: Matrix) => gl.uniformMatrix4fv(place(name), false, value),
                number: (name: string, value: number) => gl.uniform1f(place(name), value),
            };
        },

        shape({ position, normal, uv, index }: Shape) {
            const shape = gl.createVertexArray()!;
            made.push(() => gl.deleteVertexArray(shape));
            gl.bindVertexArray(shape);
            const fill = (target: number, values: BufferSource) => {
                const buffer = gl.createBuffer()!;
                made.push(() => gl.deleteBuffer(buffer));
                gl.bindBuffer(target, buffer);
                gl.bufferData(target, values, gl.STATIC_DRAW);
            };
            [position, normal, uv].forEach((values, slot) => {
                if (!values) return;
                fill(gl.ARRAY_BUFFER, new Float32Array(values));
                gl.enableVertexAttribArray(slot);
                gl.vertexAttribPointer(slot, slot === 2 ? 2 : 3, gl.FLOAT, false, 0, 0);
            });
            fill(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array(index));
            return () => {
                gl.bindVertexArray(shape);
                gl.drawElements(gl.TRIANGLES, index.length, gl.UNSIGNED_SHORT, 0);
            };
        },

        /** A picture that repeats up and down, read the way it was drawn (top at the top). */
        strip(picture: HTMLCanvasElement) {
            const texture = gl.createTexture()!;
            made.push(() => gl.deleteTexture(texture));
            gl.bindTexture(gl.TEXTURE_2D, texture);
            gl.pixelStorei(gl.UNPACK_FLIP_Y_WEBGL, true);
            gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, picture);
            gl.generateMipmap(gl.TEXTURE_2D);
            gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
        },

        free() {
            made.forEach((drop) => drop());
        },
    };
}

export type Workshop = ReturnType<typeof workshop>;
