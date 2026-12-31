# Pointing to a sister app without getting on people's nerves

**Date:** 2026-12-30
**Question:** Where may Corvy say that [Sokki](https://sokki.org), an app by the same
makers, exists, and how do others do that? What did their users mind?
**Result:** only in the settings, as their last section, and only for those who don't have
Sokki (the owner's pick from four drawings, 2026-12-31).
**Sources:** the pages linked below, read on 2026-12-30, the code of `main` (f02ae49), and
Sokki 0.2.179 with its documents, read on 2026-12-31. There are no numbers about people
who use both apps.

## What others did

| Who | What | What came of it |
|---|---|---|
| Sublime Text → Sublime Merge | menu entries such as "Open Git Repository", there also without Merge | One user: "[it's very annoying when users already decide not to install that software](https://forum.sublimetext.com/t/hide-open-git-repository-when-sublime-merge-is-not-installed/70584)". Another: "[It's ok to show them once](https://forum.sublimetext.com/t/about-sublime-merge-in-sublime-text/40901) … But if someone decides not to use Merge, it'd be nice to get rid of the clutter". A setting hides them; the first user was happy once told |
| Rectangle → Rectangle Pro | the README names it where someone asks for what only Pro does ("[Rectangle Pro has next/prev Space actions](https://github.com/rxhanson/Rectangle#readme)") | no complaint found |
| Ente Auth → Ente Photos | one sentence in the README, "[If you like the service and want to give back](https://github.com/ente/ente#readme)". In the app a banner on the settings page, only [from the 4th to the 30th day](https://github.com/ente/ente/blob/main/mobile/apps/auth/lib/ui/settings/notification_banner_widget.dart) | no complaint found |
| KDE Plasma, asking for donations | one notification a year, which can be turned off for good | On the first day its author found "[literally only … one non-positive comment](https://pointieststick.com/2024/12/02/i-think-the-donation-notification-works/)" on Reddit and KDE's forum |
| Firefox → Mozilla VPN | an ad across the whole window while people were browsing (May 2023) | withdrawn: "[we accomplished the exact opposite of what we intended](https://news.slashdot.org/story/23/05/26/1632241/mozilla-stops-firefox-fullscreen-vpn-ads-after-user-outrage)" |
| Ubuntu → Ubuntu Pro | a message in the output of every `apt upgrade` (October 2022) | a bug rated critical, reported by an Ubuntu developer: hooks should not "[display information irrelevant at the specific point](https://bugs.launchpad.net/ubuntu/+source/ubuntu-advantage-tools/+bug/1992026)". A command to turn it off came afterwards |
| Apple Wallet → a film by Apple | a notification with a discount (June 2025) | complaints, "[ads from my wallet app?](https://techcrunch.com/2025/06/24/iphone-customers-upset-by-apple-wallet-ad-pushing-f1-movie)"; the switch against it was only in the next system's beta |
| npm package `standard` | sponsors' messages while installing (August 2019) | [ended by its author after a few days](https://feross.org/funding-experiment-recap/) |

Two guides say the same. Apple on tips: leave out "[content that's promotional or
related to a different feature](https://developer.apple.com/design/human-interface-guidelines/offering-help)",
and promotional is also what "isn't aligned with the current context of what the
person is doing". VS Code on notifications: "[Add a Do not show again option](https://code.visualstudio.com/api/ux-guidelines/notifications)"
and don't "use for promotion".

## What follows for Corvy

1. **Only where it helps with what is on the screen.** Every case that went wrong came
   while people were doing something else.
2. **Never in front of anything:** no window, no notification, no gold, no message that
   comes back.
3. **It says whose app it is.** It must not pass for a tip by a stranger.
4. **It doesn't look like a message.**
5. **Not on the first day's screen.** Setting up asks for enough, and Corvy must not look
   as if something were missing.
6. **Whoever has Sokki sees nothing of it,** also if theirs is too old: then the settings
   say "Open Sokki".

## Four places, and why the settings

Drawn on 2026-12-30: below a voice message that has no text; once, below the list, with the
number of voice messages; in the settings; at the first recording. The first two and the
last offered Sokki for turning speech into text. The same night Corvy learned to do that
itself ([speech](2026-12-30-speech.md)), so they would have advertised what is already
there. The settings remain: whoever looks there wants to know what is possible, and nothing
has to be clicked away.

## What it may promise

| Promise | What it takes | Where it is true |
|---|---|---|
| new chats sorted into Work and Private | Sokki's language model: Gemma 4 E4B, 5.1 GB with its draft model | Apple silicon. Sokki has [none for Intel](https://github.com/feynnon/sokki#what-you-need), and its setup offers it from 12 GB of memory on |
| the text of long voice messages tidied up | the same; a text of fewer than 25 words stays as it is | the same |
| dictating in every other app | the speech model, about 1 GB | every Mac Sokki runs on |

So on a Mac that can't have the language model the section names only the last one, and the
setting for sorting says that it doesn't work there. Before, it asked people with an Intel
Mac to get Sokki for something Sokki can't do on it. The language model doesn't come by
itself: it is loaded in Sokki, under Models.
