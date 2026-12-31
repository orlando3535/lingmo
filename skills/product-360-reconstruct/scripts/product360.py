#!/usr/bin/env python3
"""Small image/video helpers for the product-360-reconstruct skill.

Only depends on Python 3 and Pillow. ffmpeg/ffprobe are required for video.
Run `python product360.py -h` for commands.
"""
from __future__ import annotations

import argparse
import json
import math
import shutil
import subprocess
import sys
from pathlib import Path

try:
    from PIL import Image, ImageDraw, ImageFont
except ImportError as exc:  # pragma: no cover
    raise SystemExit("需要 Pillow：python -m pip install pillow") from exc

for _stream in (sys.stdout, sys.stderr):
    if hasattr(_stream, "reconfigure"):
        try:
            _stream.reconfigure(encoding="utf-8", errors="replace")
        except Exception:
            pass

RESAMPLE = Image.Resampling.LANCZOS


def font(size: int = 14):
    try:
        return ImageFont.truetype("arial.ttf", size)
    except Exception:
        try:
            return ImageFont.load_default(size=size)
        except Exception:
            return ImageFont.load_default()


def fit_into(image: Image.Image, max_w: int, max_h: int) -> Image.Image:
    w, h = image.size
    scale = min(max_w / max(w, 1), max_h / max(h, 1))
    nw, nh = max(1, round(w * scale)), max(1, round(h * scale))
    return image.resize((nw, nh), RESAMPLE)


def label(canvas: Image.Image, xy, text: str, size: int = 13) -> None:
    draw = ImageDraw.Draw(canvas, "RGBA")
    f = font(size)
    pad = 4
    box = draw.textbbox((0, 0), text, font=f)
    tw, th = box[2] - box[0], box[3] - box[1]
    x, y = xy
    draw.rectangle([x, y, x + tw + pad * 2, y + th + pad * 2], fill=(15, 23, 42, 190))
    draw.text((x + pad, y + pad - box[1]), text, font=f, fill=(255, 255, 255, 255))


def make_sheet(paths: list[Path], out: Path, cols: int | None, thumb: int, labels: list[str] | None = None,
               title: str | None = None) -> None:
    if not paths:
        raise SystemExit("没有图片。")
    images = []
    for p in paths:
        with Image.open(p) as im:
            images.append(im.convert("RGBA").copy())
    cols = cols or math.ceil(math.sqrt(len(images)))
    rows = math.ceil(len(images) / cols)
    gap = 10
    pad = 14
    header = 34 if title else 0
    cell_w = thumb + gap
    cell_h = thumb + gap + 18
    width = cols * cell_w + gap
    height = rows * cell_h + gap + pad + header
    canvas = Image.new("RGBA", (width, height), (244, 246, 251, 255))
    draw = ImageDraw.Draw(canvas)
    if title:
        draw.rectangle([0, 0, width, header], fill=(255, 255, 255, 255))
        label(canvas, (12, 7), title, 15)
    for i, (p, im) in enumerate(zip(paths, images)):
        r, c = divmod(i, cols)
        x = gap + c * cell_w
        y = header + pad + r * cell_h
        fit = fit_into(im, thumb, thumb)
        ox = x + (thumb - fit.width) // 2
        oy = y + (thumb - fit.height) // 2
        canvas.alpha_composite(fit, (ox, oy))
        text = labels[i] if labels and i < len(labels) else p.name
        label(canvas, (x + 2, y + thumb + 2), text, 12)
    out.parent.mkdir(parents=True, exist_ok=True)
    canvas.convert("RGB").save(out)


def cmd_frames(args: argparse.Namespace) -> None:
    if not shutil.which("ffmpeg") or not shutil.which("ffprobe"):
        raise SystemExit("需要 ffmpeg/ffprobe，请先安装并加入 PATH。")
    video = Path(args.video)
    if not video.exists():
        raise SystemExit(f"视频不存在：{video}")
    out_dir = Path(args.out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    probe = subprocess.run(
        ["ffprobe", "-v", "error", "-show_entries", "format=duration",
         "-of", "default=nw=1:nk=1", str(video)],
        capture_output=True, text=True, check=True,
    )
    duration = float(probe.stdout.strip() or 0)
    if duration <= 0:
        raise SystemExit("无法读取视频时长。")
    start = args.start if args.start is not None else 0.0
    end = args.end if args.end is not None else duration
    count = max(1, int(args.count))
    for old in out_dir.glob("frame-*.png"):
        old.unlink()
    frames: list[Path] = []
    labels: list[str] = []
    vf = f"scale='min({args.max_size},iw)':-2"
    for i in range(count):
        t = start + (end - start) * (i + 0.5) / count
        target = out_dir / f"frame-{i:03d}.png"
        actual_t = t
        # Seeking exactly at the end of a video can yield no frame. Step back a
        # little and retry; the last sampled frames still stay inside the clip.
        candidates = [t, t - 0.25, t - 0.5, t - 1.0, t - 2.0]
        for candidate in candidates:
            if candidate < start:
                continue
            subprocess.run(
                ["ffmpeg", "-y", "-loglevel", "error", "-ss", f"{candidate:.3f}", "-i", str(video),
                 "-frames:v", "1", "-vf", vf, str(target)],
                check=False,
            )
            if target.exists():
                actual_t = candidate
                break
        if not target.exists():
            raise SystemExit(f"第 {i} 帧提取失败（t={t:.2f}s），视频可能过短或编码异常。")
        frames.append(target)
        labels.append(f"t={actual_t:.2f}s")
    contact = Path(args.contact_sheet) if args.contact_sheet else out_dir / "contact-sheet.png"
    make_sheet(frames, contact, args.cols, args.thumb, labels, title=f"{video.name} · {duration:.1f}s")
    print(f"已提取 {len(frames)} 帧到 {out_dir}")
    print(f"关键帧拼图：{contact}")


def cmd_sheet(args: argparse.Namespace) -> None:
    paths = [Path(p) for p in args.images]
    make_sheet(paths, Path(args.out), args.cols, args.thumb, None, title=args.title)
    print(f"拼图：{args.out}")


def draw_grid(image: Image.Image, cols: int, rows: int) -> Image.Image:
    img = image.convert("RGBA").copy()
    overlay = Image.new("RGBA", img.size, (0, 0, 0, 0))
    draw = ImageDraw.Draw(overlay)
    w, h = img.size
    for i in range(1, cols):
        x = round(w * i / cols)
        draw.line([(x, 0), (x, h)], fill=(79, 70, 229, 120), width=1)
    for j in range(1, rows):
        y = round(h * j / rows)
        draw.line([(0, y), (w, y)], fill=(79, 70, 229, 120), width=1)
    img = Image.alpha_composite(img, overlay)
    for i in range(cols + 1):
        x = min(w - 1, round(w * i / cols))
        label(img, (max(0, min(x, w - 46)), 4), f"{i * 100 // cols}%", 11)
    for j in range(rows + 1):
        y = min(h - 1, round(h * j / rows))
        label(img, (4, max(0, min(y, h - 22))), f"{j * 100 // rows}%", 11)
    return img


def cmd_grid(args: argparse.Namespace) -> None:
    image = Image.open(args.image)
    out = draw_grid(image, args.cols, args.rows or args.cols)
    Path(args.out).parent.mkdir(parents=True, exist_ok=True)
    out.convert("RGB").save(args.out)
    print(f"网格图：{args.out}")


def parse_offset(text: str) -> tuple[int, int]:
    parts = text.replace(" ", "").split(",")
    if len(parts) != 2:
        raise SystemExit("--offset 需要 x,y，例如 10,-20")
    return int(parts[0]), int(parts[1])


def cmd_compare(args: argparse.Namespace) -> None:
    ref_path = Path(args.reference)
    render_path = Path(args.render)
    ref = Image.open(ref_path).convert("RGBA")
    render = Image.open(render_path).convert("RGBA")
    scale = float(args.scale)
    target_h = max(1, round(ref.height * scale))
    target_w = max(1, round(render.width * target_h / max(render.height, 1)))
    render = render.resize((target_w, target_h), RESAMPLE)
    if args.render_on_white:
        white = Image.new("RGBA", render.size, (255, 255, 255, 255))
        render = Image.alpha_composite(white, render)
    offset = parse_offset(args.offset)
    layer = Image.new("RGBA", ref.size, (0, 0, 0, 0))
    layer.paste(render, offset)
    image_data = layer.load()
    if args.alpha < 1.0:
        for y in range(layer.height):
            for x in range(layer.width):
                r, g, b, a = image_data[x, y]
                if a:
                    image_data[x, y] = (r, g, b, int(a * args.alpha))
    overlay = Image.alpha_composite(ref, layer)
    prefix = Path(args.out)
    prefix.parent.mkdir(parents=True, exist_ok=True)
    overlay_path = prefix.with_name(prefix.name + "-overlay.png")
    overlay.convert("RGB").save(overlay_path)
    side = Image.new("RGBA", (ref.width * 3 + 20, ref.height + 40), (244, 246, 251, 255))
    side.alpha_composite(ref, (0, 40))
    side.alpha_composite(render, (ref.width + 10, 40))
    side.alpha_composite(overlay, (ref.width * 2 + 20, 40))
    draw = ImageDraw.Draw(side)
    label(side, (4, 6), "REFERENCE", 14)
    label(side, (ref.width + 14, 6), "RENDER", 14)
    label(side, (ref.width * 2 + 24, 6), "OVERLAY", 14)
    side_path = prefix.with_name(prefix.name + "-side.png")
    side.convert("RGB").save(side_path)
    print(f"叠加图：{overlay_path}")
    print(f"对比图：{side_path}")


def cmd_gif(args: argparse.Namespace) -> None:
    frames_dir = Path(args.frames_dir)
    paths = sorted(frames_dir.glob("frame-*.png"))
    if not paths:
        raise SystemExit(f"{frames_dir} 里没有 frame-*.png")
    images = []
    for p in paths:
        with Image.open(p) as im:
            img = im.convert("RGBA")
            img = fit_into(img, args.size, args.size)
            bg = Image.new("RGBA", (args.size, args.size), (244, 246, 251, 255))
            bg.alpha_composite(img, ((args.size - img.width) // 2, (args.size - img.height) // 2))
            images.append(bg.convert("P", palette=Image.Palette.ADAPTIVE))
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    duration = max(20, round(1000 / max(args.fps, 0.1)))
    images[0].save(out, save_all=True, append_images=images[1:], duration=duration, loop=0, disposal=2)
    print(f"GIF：{out}（{len(images)} 帧，{duration}ms/帧）")
    meta = frames_dir / "turntable.json"
    if meta.exists():
        print(f"转台元数据：{meta}")


def main() -> None:
    parser = argparse.ArgumentParser(description="product-360 reconstruct helpers")
    sub = parser.add_subparsers(dest="command", required=True)

    p = sub.add_parser("frames", help="从视频均匀抽帧并做关键帧拼图")
    p.add_argument("video")
    p.add_argument("--out-dir", "-o", default="frames")
    p.add_argument("--count", type=int, default=12)
    p.add_argument("--start", type=float)
    p.add_argument("--end", type=float)
    p.add_argument("--max-size", type=int, default=1600)
    p.add_argument("--contact-sheet", default="")
    p.add_argument("--cols", type=int)
    p.add_argument("--thumb", type=int, default=300)
    p.set_defaults(func=cmd_frames)

    p = sub.add_parser("sheet", help="把多张图片做成带标签的拼图")
    p.add_argument("images", nargs="+")
    p.add_argument("--out", "-o", required=True)
    p.add_argument("--cols", type=int)
    p.add_argument("--thumb", type=int, default=300)
    p.add_argument("--title", default="")
    p.set_defaults(func=cmd_sheet)

    p = sub.add_parser("grid", help="给参考图叠加百分比网格，帮助量比例")
    p.add_argument("image")
    p.add_argument("--out", "-o", required=True)
    p.add_argument("--cols", type=int, default=10)
    p.add_argument("--rows", type=int)
    p.set_defaults(func=cmd_grid)

    p = sub.add_parser("compare", help="参考图与渲染图并排/叠加")
    p.add_argument("--reference", "-r", required=True)
    p.add_argument("--render", required=True)
    p.add_argument("--out", "-o", required=True, help="输出前缀，不带扩展名")
    p.add_argument("--scale", type=float, default=1.0, help="render 高度 = 参考图高度 × scale")
    p.add_argument("--offset", default="0,0")
    p.add_argument("--alpha", type=float, default=0.5)
    p.add_argument("--render-on-white", action="store_true")
    p.set_defaults(func=cmd_compare)

    p = sub.add_parser("gif", help="把 turntable 帧合成动图")
    p.add_argument("--frames-dir", required=True)
    p.add_argument("--out", "-o", required=True)
    p.add_argument("--fps", type=float, default=2.0)
    p.add_argument("--size", type=int, default=480)
    p.set_defaults(func=cmd_gif)

    args = parser.parse_args()
    args.func(args)


if __name__ == "__main__":
    main()
