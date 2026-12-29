const chrome = ["#1a1511", "#9e835c", "#fff6dc", "#b7c9cf", "#455055", "#131b19", "#cab99b", "#fff1b9", "#4c3220"];
const brass = ["#3e1c06", "#995314", "#fff5b9", "#efaa3e", "#9c520e", "#4f2305", "#c77a1e", "#ffdf78", "#5c2e0b"];

// All geometry is in the cabinet artwork's original coordinates.
function lever(ctx: CanvasRenderingContext2D, pull: number) {
    const y = 292 + 448 * Math.min(1, Math.max(0, pull));
    const metal = (x: number, y: number, width: number, height: number, palette: string[], upright = false) => {
        const gradient = ctx.createLinearGradient(x, y, upright ? x + width : x, upright ? y : y + height);
        palette.forEach((color, i) => gradient.addColorStop(i / (palette.length - 1), color));
        ctx.fillStyle = gradient;
        ctx.beginPath();
        if (ctx.roundRect) ctx.roundRect(x, y, width, height, Math.min(width, height, 12) / 2);
        else ctx.rect(x, y, width, height);
        ctx.fill();
        ctx.strokeStyle = "#2a1007";
        ctx.lineWidth = 1.2;
        ctx.stroke();
    };

    metal(1249, 561, 12, 126, brass);
    metal(1259, 566, 11, 116, brass);
    metal(1269, 577, 13, 94, brass);
    metal(1281, 591, 37, 66, chrome);
    metal(1306, 581, 70, 86, brass);
    metal(1310, 578, 9, 92, brass);
    metal(1365, 578, 9, 92, brass);
    metal(1374, 591, 8, 66, brass);

    ctx.save();
    ctx.translate(1342, 624);
    // Project each collar along the spindle as it rotates towards the viewer.
    ctx.scale(1, (624 - y) / 332);
    metal(-12, -332, 24, 296, chrome, true);
    metal(-18, -64, 36, 28, brass, true);
    metal(-22, -50, 44, 7, brass, true);
    metal(-16, -282, 32, 36, brass, true);
    metal(-23, -273, 46, 9, brass, true);
    ctx.restore();

    ctx.save();
    ctx.translate(1342, y);
    const ellipse = (x: number, y: number, rx: number, ry: number, color: string | CanvasGradient) => {
        ctx.beginPath();
        ctx.ellipse(x, y, rx, ry, -0.52, 0, Math.PI * 2);
        ctx.fillStyle = color;
        ctx.fill();
    };
    const ruby = ctx.createRadialGradient(-24, -32, 2, 0, 0, 63);
    ruby.addColorStop(0, "#ffcc9c");
    ruby.addColorStop(0.18, "#ff5143");
    ruby.addColorStop(0.42, "#ee1007");
    ruby.addColorStop(0.72, "#920007");
    ruby.addColorStop(0.9, "#510006");
    ruby.addColorStop(0.975, "#bd2914");
    ruby.addColorStop(1, "#4c1205");
    ellipse(0, 0, 63, 63, ruby);
    const bounce = ctx.createRadialGradient(9, 40, 0, 9, 40, 39);
    bounce.addColorStop(0, "#ff4a17bb");
    bounce.addColorStop(1, "#ff341200");
    ctx.clip();
    ellipse(9, 40, 39, 39, bounce);
    ellipse(-22, -34, 12, 7, "#fffbea");
    ellipse(-5, -43, 4, 3, "#ffedb4");
    ellipse(-51, -16, 3, 5, "#ffd088");
    ellipse(52, 8, 2, 8, "#ffa950");
    ctx.restore();
}

export function createFallback(canvas: HTMLCanvasElement, strip: HTMLCanvasElement) {
    const ctx = canvas.getContext("2d")!;

    function draw(positions: number[], speeds: number[], pull: number) {
        ctx.setTransform(canvas.width / 1672, 0, 0, canvas.height / 941, 0, 0);
        ctx.clearRect(0, 0, 1672, 941);
        ctx.save();
        ctx.beginPath();
        ctx.rect(540, 327, 583, 253);
        ctx.clip();
        const height = strip.height / strip.width * 185;
        [633, 832, 1030].forEach((x, i) => {
            const speed = speeds[i];
            const samples = speed > 0.02 ? 5 : 1;
            ctx.globalAlpha = 1 / samples;
            ctx.globalCompositeOperation = "lighter";
            for (let j = 0; j < samples; j++) {
                const offset = positions[i] * 185 - height / 2 + (j - (samples - 1) / 2) * 13 * speed;
                // The texture wraps every seven stops, including negative rotations.
                const top = 451 + offset - Math.ceil((451 + offset - 327) / height) * height;
                ctx.drawImage(strip, x - 91, top, 182, height);
                if (top + height < 580) ctx.drawImage(strip, x - 91, top + height, 182, height);
            }
        });
        // Let the original reel's shadows show through the ink at the edges.
        const fade = ctx.createLinearGradient(0, 327, 0, 580);
        fade.addColorStop(0, "#0002");
        fade.addColorStop(0.22, "#000");
        fade.addColorStop(0.77, "#000");
        fade.addColorStop(1, "#0002");
        ctx.globalAlpha = 1;
        ctx.globalCompositeOperation = "destination-in";
        ctx.fillStyle = fade;
        ctx.fillRect(540, 327, 583, 253);
        ctx.restore();
        lever(ctx, pull);
    }

    return {
        draw,
        dispose() {
            ctx.clearRect(0, 0, 1672, 941);
        },
    };
}
