# The first picture of a video: why it stayed empty, and where it comes from

Date: 2026-12-30. Task: in the chat a video had its triangle and its length, but no picture. Find the cause in the WebKit
of macOS, not only in the one of the tests, and the smallest way that works every time. Measured on an M1 Pro with macOS
26.7: a page in a `WKWebView` on a hidden display, with `media://` answered as the app does it, and all 83 videos of one
real index (MP4, 60 from WhatsApp, 21 from Signal, 2 others; only numbers were written down).

**Result:** 58 of 83 stayed empty. Now 83 of 83 have their picture, half of them within 0.1 to 0.15 s, the slowest after
0.33 s on a very busy Mac. After that it is kept in the index, and the video isn't read for it again.

## What went wrong

The window went to 0.01 s and drew the video into a canvas when `seeked` came.

- **`seeked` comes too early.** WebKit says so before the picture has reached the page. `drawImage` then draws nothing and
  reports no error. It also waits for the picture, up to a second, and the window stands still that long.
- **There is no picture at 0.01 s in some.** Videos with B-frames and without an edit list begin at 0.08 s, as 2 of the 83.
  Asked for an earlier time, WebKit never shows one.
- **No test saw it.** They looked at how wide the canvas is, and the WebKit of Playwright has the picture in time.

## What it does now

- It asks for no time and waits until WebKit says that a picture is there to be seen (`requestVideoFrameCallback`), 10 to
  35 ms after `loadeddata`. The longest the window then stands still is 9 to 12 ms.
- WebKit now and then forgets to say so while other videos play: 6 of 200 in the one of Playwright, none of 249 in the one
  of macOS. So after half a second the window looks for itself.
- If the first picture has one colour all over, it takes one from 0.5, 1, 2 or 4 s.
- If none comes (a file that was cut off), the video is black with its triangle and can still be clicked. An error of the
  player makes it a file, as before.

## Why the window draws it, and not the app

| | |
|---|---|
| WebKit in the window | reads files from strangers in a sandbox that is there anyway; has a picture of exactly what the window can play, WebM too |
| `AVAssetImageGenerator` in the app | as quick, but would open files from strangers in the app itself, and has no WebM (error -11828) |
| `qlmanage`, as for videos you send | a program of its own for each video, 0.5 to 2 s |

The picture is a JPEG of at most 840 × 640 (twice what is shown), 61 KB in the middle, 6 MB for all 83. It is in the index
and not in a folder, because there it goes in the same step as the message when that is deleted.

Sources: the measurements above; [requestVideoFrameCallback](https://wicg.github.io/video-rvfc/);
[WebKit's player](https://github.com/WebKit/WebKit/blob/main/Source/WebCore/platform/graphics/avfoundation/objc/MediaPlayerPrivateAVFoundationObjC.mm).
