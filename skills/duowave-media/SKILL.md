---
name: duowave-media
description: Films and sound cut, joined, converted; their words
---

# Films and sound by ffmpeg

Cut, join, turn, speed up, make smaller, make a GIF, take the sound out, add music or subtitles, blur, take frames: all of
it is `ffmpeg`, and `ffprobe` tells what a file is. Both are in your machine. If the shell does not find them:
`apt-get update && apt-get install -y ffmpeg`.

**Not this:** a film made of nothing from words, which is a model's work and not ffmpeg's.

## The order of work

1. **Look first.** Its length, its size, whether it has sound, whether it is turned:
   ```sh
   ffprobe -v error -show_entries format=duration,size:stream=index,codec_type,codec_name,width,height,r_frame_rate,channels:stream_side_data=rotation -of json in.mp4
   ```
   To know what is in it, take eight frames over its length and look at them (`fps=8/<seconds>`):
   ```sh
   ffmpeg -v error -y -i in.mp4 -vf "fps=8/42,scale=640:-2" frame-%d.jpg
   ```
2. **A new file each time.** Never write over the person's file. The result goes into the task's folder under a name that
   says what it is: `отпуск, 30 секунд.mp4`.
3. **All the wishes in one command.** Each new pass makes the picture worse: cut, turn and make smaller at once, in one
   `-vf` with commas.
4. **Look at what came out**: `ffprobe` again (the length, the sound, the size), and a frame at the start, in the middle and
   at the end. A black frame, a lost sound or a stretched face is not a result.
5. **Show it** with `show_card` (`duowave-show`), the last good one only. Say its length and its size.

## What every film needs

`-c:v libx264 -crf 20 -preset veryfast -pix_fmt yuv420p -c:a aac -b:a 160k -movflags +faststart`

It plays everywhere, on phones too. Below it is written as `$OUT`. `-crf` 18 is nearly the original, 28 is small. The sides
must be even: `scale=1280:-2`, never `-1`. No sound in it: `-an` in place of the two for sound.

Your machine is small: 2 GB of memory, or 0.7 GB in the light one (`free -m`), and no video card. So `veryfast` for
anything longer than a minute, no `libx265` or `av1` unless asked, and no `reverse` or `minterpolate` on more than some
seconds: they hold the whole clip in memory. With less than 1 GB a 4K film comes out as 1080p (`scale=1920:-2`) or is cut
with `-c copy`: 4K into 4K does not fit there, so say it. A command that ended with `Killed` or code 137 had no memory left:
again with `-threads 2` and a smaller picture. A long film goes in the background with its progress into a file
(`-progress progress.txt -nostats`). Give `-y -v error` always: ffmpeg stops at a question nobody answers.

## The usual wishes

```sh
# From 0:15 to 0:42, to the frame. `-ss` before `-i` is quick, `-t` is the length.
ffmpeg -v error -y -ss 15 -i in.mp4 -t 27 $OUT out.mp4
# The same in a second and with nothing lost, but it begins at the nearest key frame, up to some seconds earlier.
ffmpeg -v error -y -ss 15 -i in.mp4 -t 27 -c copy -avoid_negative_ts make_zero out.mp4
# A piece taken out of the middle: 0-10 and 20-end stay.
ffmpeg -v error -y -i in.mp4 -vf "select='not(between(t,10,20))',setpts=N/FRAME_RATE/TB" -af "aselect='not(between(t,10,20))',asetpts=N/SR/TB" $OUT out.mp4
# Two films joined, whatever their sizes.
ffmpeg -v error -y -i a.mp4 -i b.mp4 -filter_complex "[0:v]scale=1280:720:force_original_aspect_ratio=decrease,pad=1280:720:-1:-1,setsar=1,fps=30[v0];[1:v]scale=1280:720:force_original_aspect_ratio=decrease,pad=1280:720:-1:-1,setsar=1,fps=30[v1];[v0][0:a][v1][1:a]concat=n=2:v=1:a=1[v][a]" -map "[v]" -map "[a]" $OUT out.mp4
# For a phone's screen, 9:16, the middle kept. Look at a frame: move the crop to where the face is.
ffmpeg -v error -y -i in.mp4 -vf "crop=ih*9/16:ih,scale=1080:1920" $OUT out.mp4
# Turned a quarter clockwise. Twice as fast. (`atempo` takes 0.5 to 2: four times is `atempo=2,atempo=2`.)
ffmpeg -v error -y -i in.mp4 -vf "transpose=1" $OUT out.mp4
ffmpeg -v error -y -i in.mp4 -vf "setpts=PTS/2" -af "atempo=2" $OUT out.mp4
# A GIF: some seconds, 480 wide, 12 frames a second. Longer or wider is tens of megabytes: offer a small mp4 instead.
ffmpeg -v error -y -ss 5 -t 4 -i in.mp4 -vf "fps=12,scale=480:-2:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse" out.gif
# One frame, whole.
ffmpeg -v error -y -ss 15 -i in.mp4 -frames:v 1 -q:v 2 out.jpg
# The sound alone. The film with no sound. Music in place of the sound, as long as the film.
ffmpeg -v error -y -i in.mp4 -vn -c:a libmp3lame -q:a 2 out.mp3
ffmpeg -v error -y -i in.mp4 -an -c:v copy out.mp4
ffmpeg -v error -y -i in.mp4 -stream_loop -1 -i music.mp3 -map 0:v -map 1:a -c:v copy -c:a aac -b:a 160k -shortest out.mp4
# Music under the voice, the voice in front.
ffmpeg -v error -y -i in.mp4 -stream_loop -1 -i music.mp3 -filter_complex "[1:a]volume=0.15[m];[0:a][m]amix=inputs=2:duration=first:normalize=0[a]" -map 0:v -map "[a]" -c:v copy -c:a aac -b:a 160k out.mp4
# Subtitles one can switch off. Subtitles in the picture: the only ones a messenger shows.
ffmpeg -v error -y -i in.mp4 -i words.srt -map 0 -map 1 -c copy -c:s mov_text out.mp4
ffmpeg -v error -y -i in.mp4 -vf "subtitles=words.srt" $OUT out.mp4
# A place hidden: x, y, width and height of it, by a frame you looked at.
ffmpeg -v error -y -i in.mp4 -filter_complex "[0:v]crop=300:120:40:560,boxblur=20[b];[0:v][b]overlay=40:560" $OUT out.mp4
# Fades: half a second in, half a second out before the 42nd.
ffmpeg -v error -y -i in.mp4 -vf "fade=in:st=0:d=0.5,fade=out:st=41.5:d=0.5" -af "afade=in:st=0:d=0.5,afade=out:st=41.5:d=0.5" $OUT out.mp4
```

**Loud and quiet.** To make the voice as loud as elsewhere, twice: measure, then set by what was measured. Once only is
worse, it breathes.

```sh
ffmpeg -hide_banner -i in.mp4 -af "loudnorm=I=-16:TP=-1.5:LRA=11:print_format=json" -vn -f null - 2>&1 | tail -12
ffmpeg -v error -y -i in.mp4 -af "loudnorm=I=-16:TP=-1.5:LRA=11:measured_I=-23.1:measured_TP=-5.2:measured_LRA=7.4:measured_thresh=-33.5:offset=0.3:linear=true" -ar 48000 -c:v copy -c:a aac -b:a 160k out.mp4
```

**Not bigger than N megabytes.** The whole rate is `N * 8000 / seconds` kbit/s. Take off 128 for the sound, give the rest
to the picture in two passes, and make it smaller if that is under about 800 for 720p:

```sh
ffmpeg -v error -y -i in.mp4 -vf "scale=1280:-2" -c:v libx264 -b:v 1400k -pass 1 -an -f null /dev/null
ffmpeg -v error -y -i in.mp4 -vf "scale=1280:-2" -c:v libx264 -b:v 1400k -pass 2 -pix_fmt yuv420p -c:a aac -b:a 128k -movflags +faststart out.mp4
```

**Words in the picture** (`drawtext`, `subtitles`) need a font with the letters of their language. Look at a frame: squares
in place of letters mean there is none, `apt-get install -y fonts-dejavu-core` brings Latin, Cyrillic and Greek. If
`ffmpeg -filters` has no `subtitles` or `drawtext`, this build cannot put words in: give the subtitles one can switch off
and say so.

## What is said in it

Your machine has no ears, the home has: DuoWave's tool `hear_file` gives the words of a film or a recording in lines, each
with its time. Never guess what is said, and never install a recogniser of your own.

- `file` is the path as it is in your machine, in `/opt/data/DuoWave`. A film elsewhere: copy it there, or its sound alone.
  No conversion is needed: MP4, MOV, MP3 and M4A are taken as they are. If the answer says that the home's computer cannot
  read the file, give it a WAV:
  `ffmpeg -v error -y -i in.mp4 -vn -ac 1 -ar 16000 -c:a pcm_s16le /opt/data/DuoWave/Agent/talk.wav`.
- The tool has `send`? Then you work on a computer of your own, not in the home's machine: it tells you how to send a file.
- A long one comes in parts: the answer names the second to go on from, call again with it as `from`. For one place ask
  only for it, by `from` and `to`.
- `words: true` gives the time of each word, where the home's hearing can. Without it a cut goes between two lines.
- `language` only when you know it. It does not tell who speaks: do not make up names for the voices.
- The tool says when the home hears in a cloud. Then tell the person that the sound leaves the home before you send it.

**Subtitles** are those lines in a file `words.srt`, up to some 80 letters each, a longer line cut in two by its time:

```
1
00:00:01,200 --> 00:00:03,900
Good morning, everyone.
```

**Pauses taken out, a phrase taken out:** the times of the lines are the pieces that stay. Leave 0.15 s before a line and
0.25 s after it, or the words sound bitten off.

## When the wish is not clear

«Сделай короче», «сделай красиво»: take the frames, choose, make it and say what you chose, with the seconds. Ask only when
a mistake costs much, as with an hour of film. A mark of the person on the film has its second and its place: change that
place, not the whole film.
