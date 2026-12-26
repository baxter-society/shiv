#!/usr/bin/env bash
# Stage 2 Production Assembly for Shiv Brass Noir 24.000 s (1440f @ 60fps, 120 BPM) Promo Film.
# Composites Baku 3D Intro (240f) & Outro (360f) with Bloodshot lossless gbrp matte passes
# (overlay_bg=1 black + overlay_bg=2 white, CinemaGrade.none) via exact 3-stage gbrp blend,
# joins Bloodshot Acts II-IV (840f), muxes mastered soundtrack.wav (-16.5 LUFS, <= -1.6 dBTP),
# and exports shiv-promo-master.mp4, shiv-promo-web.mp4 (<15 MiB, BT.709, +faststart),
# shiv-promo-poster.{png,webp}, and contact-sheet.png.
set -euo pipefail

SHIV_ROOT="/home/luxus/projects/shiv"
BS_WRAPPER="$SHIV_ROOT/shiv_film/bloodshot/run_bloodshot.sh"
TMP_DIR="$SHIV_ROOT/shiv_film/bloodshot/tmp"
OUT_DIR="$SHIV_ROOT/shiv_film/out"
BAKU_FRAMES="$SHIV_ROOT/shiv_film/baku/frames"
INTRO_PATTERN="${INTRO_PATTERN:-$BAKU_FRAMES/intro/frame_%04d.png}"
OUTRO_PATTERN="${OUTRO_PATTERN:-$BAKU_FRAMES/outro/frame_%04d.png}"
SOUNDTRACK="$TMP_DIR/soundtrack.wav"

mkdir -p "$TMP_DIR/prod" "$OUT_DIR"

echo "== 1. Verify soundtrack.wav exists =="
test -s "$SOUNDTRACK"

echo "== 2. Ensure Bloodshot lossless gbrp matte passes exist (Act I: f0..240, Act V: f1080..1440) =="
[[ -s "$TMP_DIR/prod/act1_b.rgb.mov" ]] || "$BS_WRAPPER" run --render "$TMP_DIR/prod/act1_b.rgb.mov" --from f0 --to f240 --set overlay_bg=1 --no-verify --no-audio
[[ -s "$TMP_DIR/prod/act1_w.rgb.mov" ]] || "$BS_WRAPPER" run --render "$TMP_DIR/prod/act1_w.rgb.mov" --from f0 --to f240 --set overlay_bg=2 --no-verify --no-audio
[[ -s "$TMP_DIR/prod/act5_b.rgb.mov" ]] || "$BS_WRAPPER" run --render "$TMP_DIR/prod/act5_b.rgb.mov" --from f1080 --to f1440 --set overlay_bg=1 --no-verify --no-audio
[[ -s "$TMP_DIR/prod/act5_w.rgb.mov" ]] || "$BS_WRAPPER" run --render "$TMP_DIR/prod/act5_w.rgb.mov" --from f1080 --to f1440 --set overlay_bg=2 --no-verify --no-audio

if [[ ! -s "$TMP_DIR/prod/acts234.rgb.mov" ]]; then
  echo "== 3. Render Bloodshot Acts II-IV UI showcase (f240..1080, overlay_bg=0) =="
  "$BS_WRAPPER" run --render "$TMP_DIR/prod/acts234.rgb.mov" --from f240 --to f1080 --set overlay_bg=0 --no-verify --no-audio
else
  echo "== 3. Reusing pre-rendered Acts II-IV UI showcase ($TMP_DIR/prod/acts234.rgb.mov) =="
fi

echo "== 4. Exact 3-stage gbrp premultiplied matte composite: Act I (240f) & Act V (360f) =="
ffmpeg -y -v error -xerror -nostdin \
  -framerate 60 -start_number 0 -i "$INTRO_PATTERN" \
  -i "$TMP_DIR/prod/act1_b.rgb.mov" \
  -i "$TMP_DIR/prod/act1_w.rgb.mov" \
  -filter_complex "
    [0:v]setpts=PTS-STARTPTS,format=gbrp[bg];
    [1:v]setpts=PTS-STARTPTS,format=gbrp,split=2[b1][b2];
    [2:v]setpts=PTS-STARTPTS,format=gbrp[w];
    [w][b1]blend=all_mode=subtract[inv_a];
    [bg][inv_a]blend=all_mode=multiply[bg_m];
    [b2][bg_m]blend=all_mode=addition[out]
  " -map "[out]" -frames:v 240 -r 60 -c:v libx264rgb -crf 0 -preset ultrafast -pix_fmt gbrp \
  "$TMP_DIR/prod/act1_comp.rgb.mov"

ffmpeg -y -v error -xerror -nostdin \
  -framerate 60 -start_number 0 -i "$OUTRO_PATTERN" \
  -i "$TMP_DIR/prod/act5_b.rgb.mov" \
  -i "$TMP_DIR/prod/act5_w.rgb.mov" \
  -filter_complex "
    [0:v]setpts=PTS-STARTPTS,format=gbrp[bg];
    [1:v]setpts=PTS-STARTPTS,format=gbrp,split=2[b1][b2];
    [2:v]setpts=PTS-STARTPTS,format=gbrp[w];
    [w][b1]blend=all_mode=subtract[inv_a];
    [bg][inv_a]blend=all_mode=multiply[bg_m];
    [b2][bg_m]blend=all_mode=addition[out]
  " -map "[out]" -frames:v 360 -r 60 -c:v libx264rgb -crf 0 -preset ultrafast -pix_fmt gbrp \
  "$TMP_DIR/prod/act5_comp.rgb.mov"

echo "== 5. Encode shiv-promo-master.mp4 (BT.709, yuv420p, CRF 14, +faststart, 1440f @ 60fps) =="
ffmpeg -y -v error -xerror -nostdin \
  -i "$TMP_DIR/prod/act1_comp.rgb.mov" \
  -i "$TMP_DIR/prod/acts234.rgb.mov" \
  -i "$TMP_DIR/prod/act5_comp.rgb.mov" \
  -i "$SOUNDTRACK" \
  -filter_complex "
    [0:v]setpts=PTS-STARTPTS,fps=60,format=gbrp[v0];
    [1:v]setpts=PTS-STARTPTS,fps=60,format=gbrp[v1];
    [2:v]setpts=PTS-STARTPTS,fps=60,format=gbrp[v2];
    [v0][v1][v2]concat=n=3:v=1:a=0,scale=in_color_matrix=auto:out_color_matrix=bt709:out_range=tv,format=yuv420p,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv[vout]
  " \
  -map "[vout]" -map 3:a:0 \
  -c:v libx264 -profile:v high -level 4.2 -crf 14 -preset slow \
  -x264-params "colorprim=bt709:transfer=bt709:colormatrix=bt709" \
  -g 120 -keyint_min 60 -bf 2 \
  -colorspace bt709 -color_primaries bt709 -color_trc bt709 -color_range tv \
  -c:a aac -b:a 256k -ar 48000 -ac 2 \
  -movflags +faststart -shortest \
  "$OUT_DIR/shiv-promo-master.mp4"

echo "== 6. Encode shiv-promo-web.mp4 (< 15 MiB, BT.709, yuv420p, +faststart) =="
CRF_WEB=18
for try_crf in 18 20 22; do
  CRF_WEB="$try_crf"
  ffmpeg -y -v error -xerror -nostdin \
    -i "$TMP_DIR/prod/act1_comp.rgb.mov" \
    -i "$TMP_DIR/prod/acts234.rgb.mov" \
    -i "$TMP_DIR/prod/act5_comp.rgb.mov" \
    -i "$SOUNDTRACK" \
    -filter_complex "
      [0:v]setpts=PTS-STARTPTS,fps=60,format=gbrp[v0];
      [1:v]setpts=PTS-STARTPTS,fps=60,format=gbrp[v1];
      [2:v]setpts=PTS-STARTPTS,fps=60,format=gbrp[v2];
      [v0][v1][v2]concat=n=3:v=1:a=0,scale=in_color_matrix=auto:out_color_matrix=bt709:out_range=tv,format=yuv420p,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv[vout]
    " \
    -map "[vout]" -map 3:a:0 \
    -c:v libx264 -profile:v high -level 4.2 -crf "$CRF_WEB" -preset slow \
    -x264-params "colorprim=bt709:transfer=bt709:colormatrix=bt709" \
    -maxrate 4800k -bufsize 9600k \
    -g 120 -keyint_min 60 -bf 2 \
    -colorspace bt709 -color_primaries bt709 -color_trc bt709 -color_range tv \
    -c:a aac -b:a 192k -ar 48000 -ac 2 \
    -movflags +faststart -shortest \
    "$OUT_DIR/shiv-promo-web.mp4"
  SIZE_BYTES="$(stat -c%s "$OUT_DIR/shiv-promo-web.mp4")"
  if (( SIZE_BYTES < 15728640 )); then
    echo "shiv-promo-web.mp4: ${SIZE_BYTES} bytes (CRF ${CRF_WEB}) < 15 MiB OK"
    break
  fi
done

echo "== 7. Export hero poster (f60 post-strike) + WebP + 4x3 contact-sheet.png =="
ffmpeg -y -v error -xerror -nostdin -i "$TMP_DIR/prod/act1_comp.rgb.mov" -vf "select=eq(n\,60)" -fps_mode passthrough -frames:v 1 "$OUT_DIR/shiv-promo-poster.png"
ffmpeg -y -v error -xerror -nostdin -i "$OUT_DIR/shiv-promo-poster.png" -c:v libwebp -quality 90 "$OUT_DIR/shiv-promo-poster.webp"
SHEET_DIR="$TMP_DIR/sheet_picks"
rm -rf "$SHEET_DIR" && mkdir -p "$SHEET_DIR"
ffmpeg -y -v error -xerror -nostdin -i "$OUT_DIR/shiv-promo-web.mp4" \
  -vf "select='eq(n,0)+eq(n,30)+eq(n,60)+eq(n,264)+eq(n,414)+eq(n,534)+eq(n,684)+eq(n,804)+eq(n,894)+eq(n,984)+eq(n,1044)+eq(n,1140)'" \
  -fps_mode passthrough "$SHEET_DIR/pick_%02d.png"
"$BS_WRAPPER" sheet --in "$SHEET_DIR" --cols 4 --tile-w 640 --labels --out "$OUT_DIR/contact-sheet.png" --json
chmod 644 "$OUT_DIR/contact-sheet.png"

echo "== 8. Verify ffprobe streams & Bloodshot git-clean =="
ffprobe -v error -count_frames -show_entries \
  stream=index,codec_name,codec_type,width,height,pix_fmt,color_range,color_space,color_transfer,color_primaries,avg_frame_rate,nb_read_frames,sample_rate,channels,duration \
  -of default=noprint_wrappers=1 "$OUT_DIR/shiv-promo-web.mp4"
ls -lh "$OUT_DIR"
git -C /home/luxus/projects/bloodshot status --short
