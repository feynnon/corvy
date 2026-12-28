# Sorting chats into work and private with a local model

**Date:** 2026-12-28. **Task:** find out whether the model Sokki already has on
this Mac (Gemma 4 E4B, Q4_K_M) can sort WhatsApp and Signal chats into work and
private well enough that the user only glances over the result.

**Setup:** Sokki's llama-server, 8k context, temperature 0, answers held to a JSON
schema. Per chat: title, people, last 25 messages. A short private note says what
counts as work. 265 real chats on a copy of the index; more than half of them hold
one or two messages, because a linked device gets little history. Apple Silicon,
32 GB. Judged by title and reason only, by the agent that built this; the user's own
corrections are the real test and still to come.

| Run | Time | Work | Private | Left to review |
|---|---|---|---|---|
| 1: plain question | 7:48 min | 53 | 212 (48 unsure) | 101 |
| 2: with the rules below | 7:51 min | 48 | 217 (2 unsure) | 50 |

**What helped**

- Gemma 4 thinks although `--reasoning off` is set, uses up its tokens and returns an
  empty answer (21 of the first 40 chats). `--reasoning-budget 0` and naming the JSON
  shape in the prompt stop that: 1.8 s per chat instead of 4.8 s.
- "Advertising, spam and offers from strangers are private": run 1 called side-hustle
  and franchise ads work.
- "A chat with a colleague is work only if it is about work."
- A private chat with fewer than five messages isn't put up for review: there is
  nothing to check, and private is the default anyway. It is sorted again at ten.

**Limits:** the model is sure of itself nearly always, so "sure" is no guide to which
work labels are wrong. That is why every work label is shown in the review.

**Sources:** own runs; `llama-server --help` (build 652d559).
