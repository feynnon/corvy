// Every sentence of the window, in one place: when it shows, and what you can do then.
// Before you add one, try to leave it out. It may stay if you have to do or decide
// something, or if something you did failed (docs/design.md, "Words").
// What shows by itself, or answers a click, is made of these and nothing else: notice(),
// toast(), trouble() and updateBar() take no other text. app/tests/words.mjs reads the
// table, and finds a sentence that stands anywhere else.
// Loaded first. Its names are for all.
'use strict';

// id: [when it shows, what you can do then, the sentence]. {…} is put in, or left out.
const WORDS = {
  // --- something you did failed, and nobody knows more ---
  'failed': ['anything that failed for a reason that means nothing to you', 'do it again', 'That didn’t work. Try again.'],
  'again': ['behind a sentence that says what failed', 'do it again', 'Try again.'],
  'disk-full': ['anything that failed because the disk is full', 'make room', 'Your disk is full. Make some room, then try again.'],
  'starting': ['you send or take back before Corvy is ready', 'do it again', 'Corvy is still starting. Try again in a moment.'],
  'down': ['you send something, and a part of Corvy isn’t running', 'restart the Mac if it lasts', 'Corvy isn’t working right now. If this lasts, restart your Mac.'],

  // --- a new version (update.js) ---
  'looking': ['you chose Check for Updates', 'wait a second', 'Looking for a new version…'],
  'version-out': ['there is a new version', 'update, now or later', 'Version {version} is out.'],
  'version-newest': ['you chose Check for Updates, and there is none', 'nothing', 'You have the newest version.'],
  'look-failed': ['you chose Check for Updates, and GitHub gave no answer', 'check the connection', 'Couldn’t look for a new version. Check your internet connection.'],
  'no-updates': ['you chose Check for Updates in an app you built yourself', 'build it again', 'You built this app yourself. To update it, build it again.'],
  'updating': ['you clicked Update', 'wait', 'Updating… {percent} %'],
  'update-failed': ['you clicked Update, and it didn’t work', 'try again', 'The update didn’t work. You still have the old version.'],
  'trying-again': ['you clicked Try again', 'wait', 'Trying again…'],

  // --- what runs in the background (update.js, setup.js) ---
  'services-down': ['what fetches messages doesn’t start', 'try again, or restart the Mac', 'No new messages are arriving. Try again, or restart your Mac.'],
  'maybe-down': ['something in the background went wrong, and nobody knows what', 'try again, or restart the Mac', 'New messages may not be arriving. Try again, or restart your Mac.'],
  'not-arriving-from': ['what fetches the messages of one network doesn’t start', 'try again', 'No new messages are arriving from {names}. Try again, or restart your Mac.'],
  'not-allowed': ['Corvy is turned off under Login Items', 'turn it on', 'Turn on Corvy under Login Items. Until then, no new messages arrive.'],
  'move-first': ['the app isn’t in the Applications folder any more', 'move it there', 'Move Corvy to your Applications folder. Until then, no new messages arrive.'],
  'another-app': ['another app has Corvy’s name', 'rename it', 'Your Applications folder has another app called Corvy. Rename that one in Finder.'],
  'incomplete': ['parts of the app are missing', 'download it again', 'Corvy is damaged. Install it again. Your chats stay.'],
  'password-missing': ['the password of the chats on this Mac is gone', 'put it back', 'Corvy can’t open your chats: a file is missing. Bring it back with Time Machine: {file}'],
  'room-needed': ['too little room to go on', 'make room', 'Your disk is nearly full. Corvy needs {needs} MB of free space.'],
  'getting-ready-already': ['you clicked twice', 'wait', 'Corvy is still getting ready. Try again in a moment.'],
  'log-in-first': ['a window to log in is open', 'finish there', 'Finish logging in to your account in the other window, then try again.'],
  'set-up-failed': ['you clicked Connect for the first time, and it didn’t work', 'click Try again', 'Getting ready didn’t work. Try again.'],

  // --- the first screen (setup.js) ---
  'move': ['the app was opened from Downloads or the disk image', 'click Move and open again', 'It only works from there.'],
  'move-failed': ['you clicked Move and open again', 'do it by hand', 'That didn’t work. Drag the app to Applications in Finder, then open it there.'],
  'no-programs': ['someone built only the window', 'build the rest', 'This window was built without them. Run scripts/install.sh.'],
  'begin': ['nothing is connected yet', 'connect an app', 'Connect an app. Its chats are copied here and stay on this Mac.'],
  'risk': ['nothing is connected yet', 'decide whether you want that', 'Most networks don’t allow apps like this and may restrict your account.'],
  'getting-ready': ['you clicked Connect for the first time', 'wait', 'Getting ready…'],
  'getting-ready-long': ['the same, after 8 seconds', 'wait a minute', 'Getting ready… The first time takes a minute.'],
  'not-connected': ['logging in was called off', 'click Try again', 'Not connected.'],
  'scan': ['a window with a code opens', 'scan it', 'Scan the code in the window that opens. On your phone: {net} → Settings → Linked devices → {link}.'],
  'log-in': ['a window to log in opens', 'log in there', 'Log in to {net} in the window that opens.'],
  'open-again': ['you clicked Connect, and meanwhile everything was deleted from this Mac', 'quit and open it again', 'That didn’t work. Quit Corvy and open it again.'],
  'log-in-failed': ['logging in didn’t work', 'click Try again', 'Logging in didn’t work.'],
  'first-chats': ['the first network is connected', 'look at the chats, or connect more', 'The first chats arrive within minutes.'],

  // --- deleting everything (uninstall.js) ---
  'delete-this': ['you chose Delete Everything from This Mac', 'read on', 'Delete everything from this Mac?'],
  'deleting': ['you clicked Delete everything', 'wait', 'Deleting…'],
  'delete-failed': ['it didn’t work', 'click Try again', 'Some of it may still be here. Try again.'],
  'deleted': ['it worked', 'move the app to the Trash', 'Now move the app to the Trash too.'],
  'still-listed': ['it worked, but a network couldn’t be reached to log out', 'log out there', '{names} may still list this Mac. Remove it there, under linked devices or logins.'],

  // --- below the list of chats (app.js) ---
  'stopped': ['no part of Corvy has fetched messages for minutes', 'restart the Mac if it lasts', 'Messages stopped arriving {when}. If this lasts, restart your Mac.'],
  'logged-out': ['a network has logged this Mac out', 'click Connect', '{net} is logged out. New messages don’t arrive.'],
  'loading-older': ['a chat isn’t copied to its beginning yet', 'wait, if something is missing', 'Older messages are still loading.'],
  'connect-failed': ['you clicked Connect, and logging in didn’t work', 'click Connect again', 'Logging in to {net} didn’t work. Try again.'],
  'connect-open': ['you clicked Connect twice', 'log in there', 'The window to log in to {net} is already open. Finish there.'],

  // --- what you did with a chat, with Undo beside it (places.js, app.js, voice.js) ---
  'did-pin': ['you pinned a chat', 'undo it', 'Pinned'],
  'did-unpin': ['you unpinned a chat', 'undo it', 'Unpinned'],
  'did-settle': ['you settled a chat', 'undo it', 'Settled'],
  'did-front': ['you brought a chat back', 'undo it', 'Brought back'],
  'did-snooze': ['you snoozed a chat', 'undo it', 'Snoozed {until}'],
  'did-mute': ['you muted a chat', 'undo it', 'Muted'],
  'did-unmute': ['you unmuted a chat', 'undo it', 'Unmuted'],
  'did-many': ['the same with several', 'undo it', '{n} chats: {what}'],
  'did-move': ['you moved a chat to another space', 'undo it', 'Moved to {space}'],
  'did-keep': ['you kept a chat from agents', 'undo it', 'Chat kept from agents'],
  'did-let': ['you let agents read a chat', 'undo it', 'Agents may read this chat'],
  'did-lock': ['you locked a chat', 'undo it', 'Chat locked'],
  'did-unlock': ['you unlocked a chat', 'undo it', 'Chat unlocked'],
  'did-delete-space': ['you deleted a space', 'undo it', '{space} deleted'],
  'did-discard-words': ['you threw away what you dictated', 'undo it', 'Dictation discarded'],
  'did-discard': ['you threw away a recording', 'undo it', 'Recording discarded'],
  'about-settle': ['the pointer rests on Settle', 'click it', 'Done for now. The next message brings it back.'],
  'about-snooze': ['the pointer rests on Snooze', 'click it', 'Away until a time, or until the next message.'],
  'about-mute': ['the pointer rests on Mute', 'click it', 'New messages arrive, but the chat stays out of the way.'],
  'about-lock': ['the pointer rests on Lock chat', 'click it', 'Moves it to “Locked chats”. Opens with Touch ID or your password. Agents can’t read it.'],
  'about-unlock': ['the pointer rests on Unlock chat', 'click it', 'Moves it back to your other chats. Opens without Touch ID.'],
  'no-password-to-lock': ['you lock a chat, and the Mac has no password to ask for', 'set one', 'Chat not locked. First set a password for your Mac in System Settings.'],
  'no-password-to-open': ['you open the locked chats, and the Mac’s password was removed', 'set one', 'To open locked chats, set a password for your Mac in System Settings.'],

  // --- a space gets a name (app.js) ---
  'space-there': ['you rename a space, and another one has that name', 'take another name', 'There is already a space called “{name}”.'],
  'space-known': ['you rename a space, and agents know another one by that name', 'take another name', 'Agents still know your space “{name}” as “{id}”. Take another name.'],
  'space-was-there': ['you rename a space, and you once deleted one of that name', 'create it', 'You deleted a space called “{name}”. Create it again, or take another name.'],
  'name-too-long': ['a name for a space', 'take a shorter one', 'That name is too long.'],

  // --- in place of a list or a chat (app.js, forward.js) ---
  'pick': ['no chat is open', 'pick one', 'Pick a chat.'],
  'no-chats': ['nothing is there yet', 'click Connect an account', 'No chats yet.'],
  'no-chats-here': ['the filter leaves nothing', 'click Show all chats', 'No chats here.'],
  'empty-space': ['a new space is open', 'move a chat there', 'No chats here yet. Right-click a chat to move it here.'],
  'nothing-found': ['a search found nothing', 'search for something else', 'Nothing found.'],
  'nothing-found-here': ['a search found nothing with the filter on', 'click Search all chats', 'Nothing found here.'],
  'no-such-chat': ['you typed a name while forwarding', 'type another one', 'No chat has that name.'],
  'check-these': ['you opened Check sorting', 'move what is wrong, or say that all are right', 'These chats were sorted for you. Move what is in the wrong place.'],
  'all-checked': ['you opened Check sorting, and there is nothing', 'nothing', 'Nothing left to check.'],
  'list-failed': ['the chats can’t be read', 'open Corvy again', 'Your chats can’t be opened right now. Quit Corvy and open it again.'],
  'chat-failed': ['a chat can’t be read', 'open Corvy again', 'This chat can’t be opened right now. Quit Corvy and open it again.'],
  'link-not-opened': ['you clicked a link, and no browser or mail app took it', 'copy it', 'Your Mac couldn’t open the link. Right-click it in the message to copy it.'],
  'too-far-back': ['you clicked a quote, and the message isn’t found', 'scroll up', 'That message is further up. Scroll up to find it.'],

  // --- you wrote something (outbox.js, reply.js) ---
  'not-sent': ['a message wasn’t sent', 'click Try again or Delete below it', 'Not sent. {why}'],
  'maybe-sent': ['nobody knows whether it was sent', 'look there, so it doesn’t go twice', 'This may not have been sent. Look in {net} before you try again.'],
  'not-sent-in': ['a message in another chat wasn’t sent', 'open that chat', '{chat}: Not sent. {why}'],
  'maybe-sent-in': ['the same, and nobody knows whether it was sent', 'open that chat', '{chat}: Your message may not have been sent. Open the chat to check.'],
  'files-late': ['Corvy was quit while files for a message were still coming', 'open that chat and send again', '{chat}: Not sent, the files weren’t ready. Send it again.'],
  'maybe-gone': ['you took back a message, and it may have been sent before', 'look there', 'Your message may have been sent anyway. Check on your phone.'],
  'too-late': ['you took back a message that is on its way', 'delete it in the app on your phone', 'That message is already on its way, so it can’t be taken back.'],
  'cant-save-now': ['you send or take back, and it can’t be written down', 'do it again', 'Corvy can’t save anything right now. Try again in a moment.'],
  'stuck': ['what you sent waits for another part of Corvy that hangs', 'restart the Mac if it lasts', 'Your last messages aren’t sent yet. If this lasts, restart your Mac.'],
  'cant-save': ['what you send can’t be written down', 'leave Corvy open', 'Corvy can’t save what you send. Don’t quit until it is sent.'],
  'cant-take-back': ['you took back a message, and that can’t be written down', 'leave Corvy open', 'Don’t quit Corvy yet, or the message you took back may still be sent.'],
  'drafts-closed': ['what you had written can’t be read for now', 'send it before you quit', 'Your drafts can’t be read or saved right now. Send what you write before you quit.'],
  'drafts-lost': ['the file with drafts and unsent messages was broken', 'look whether the last messages went', 'Some drafts are lost, and your last messages may not have been sent. Check your chats.'],
  'drafts-old': ['drafts from before an update couldn’t be read', 'open Corvy again', 'Your drafts from before the update are missing. Quit Corvy and open it again.'],

  // --- files for a message (files.js) ---
  'files-missing': ['another app gave Corvy less than you dragged or pasted', 'save them first', 'Not every file arrived. Save them first, then drag them in from Finder.'],
  'no-file': ['you dragged or pasted something else', 'take a file', 'That isn’t a file or a picture.'],
  'takes-no-files': ['a file for a chat that takes none', 'send it elsewhere', 'This chat takes no files.'],
  'too-many-files': ['more files than go at once', 'send the rest after that', 'Only {most} files go at once. The rest was left out.'],
  'file-gone': ['a file isn’t there any more', 'add it again', 'The file is gone. Add it again.'],
  'file-not-loaded': ['you forward a file, and it can’t be fetched', 'do it again', '“{name}” couldn’t be loaded. Try again.'],
  'picture-not-loaded': ['you copy a picture, and it can’t be fetched', 'do it again', 'This picture couldn’t be loaded. Try again.'],
  'not-on-this-mac': ['you save something that isn’t here', 'look on your phone', 'This file isn’t on this Mac. Look on your phone.'],

  'not-allowed-file': ['macOS keeps a file from Corvy', 'copy it elsewhere', 'macOS doesn’t let Corvy read “{name}”. Copy it to another folder first.'],
  'gone-file': ['a file isn’t where it was', 'add it again', '“{name}” isn’t there any more. Add it again.'],
  'a-folder': ['you add a folder', 'compress it', '“{name}” is a folder. Right-click it in Finder and choose Compress, then send that.'],
  'not-a-file': ['you add something else', 'take a file', '“{name}” can’t be sent. Choose a file.'],
  'empty-file': ['you add a file with nothing in it', 'take another one', '“{name}” is empty.'],
  'unreadable-file': ['reading a file breaks off', 'look whether it is fine', '“{name}” can’t be read. Check whether it still opens.'],
  'no-room': ['the disk is too full for a copy', 'make room', 'Your disk is too full to send “{name}”. Make some room first.'],
  'not-prepared': ['the Mac had no time for it', 'do it again', 'Adding “{name}” didn’t work. Try again.'],
  'voice-not-prepared': ['the same with a voice message', 'do it again', 'Your voice message couldn’t be made ready to send. Try again.'],
  'changed-file': ['a file was saved while you added it', 'add it again', '“{name}” was changed just now. Add it again.'],
  'not-this-kind': ['the chat takes only some kinds', 'send another kind', 'This chat doesn’t take files like “{name}”.'],
  'many-pages': ['a picture with several pages', 'save it as a PDF', '“{name}” has several pages. Save it as a PDF first.'],
  'too-long': ['a video that stays too large', 'cut it', '“{name}” is over {most}, even made smaller. Send a shorter video.'],
  'broken-file': ['a picture or video that can’t be opened', 'compress it', '“{name}” can’t be opened as a {what}. To send it anyway, right-click it in Finder and choose Compress.'],
  'too-large': ['a file is larger than the chat takes', 'send a smaller one', '“{name}” is too large: {size}. This chat takes up to {most}.'],
  'too-large-here': ['you open or save a very large file', 'look on your phone', 'This file is too large to open here. Look on your phone.'],
  'file-late': ['Corvy was quit while a file was made ready', 'send the words, or delete it', '“{name}” wasn’t ready when Corvy was closed.'],
  'files-late-closed': ['Corvy was quit while files were still coming', 'send the words, or delete it', 'The files weren’t ready when Corvy was closed.'],
  'slept': ['the Mac slept before a message went out', 'click Try again', 'The Mac was asleep.'],
  'closed': ['Corvy was closed before a message went out', 'click Try again', 'Corvy was closed.'],
  'program-stopped': ['a message from a program you stopped', 'send it yourself, or delete it', '“{by}” isn’t allowed to send messages as you any more.'],

  // --- forwarding (forward.js) ---
  'forward-absent': ['you forward something that isn’t on this Mac', 'do it on your phone', 'This file isn’t on this Mac. Forward it on your phone.'],
  'forward-once': ['you forward something that may be seen once', 'nothing', 'This can only be seen once, so it can’t be forwarded.'],
  'forward-moves': ['you forward a sticker that moves', 'send another one', 'This sticker only works in WhatsApp.'],
  'forward-live': ['you forward a live location', 'nothing', 'A live location can’t be forwarded.'],
  'forward-empty': ['you forward a message with nothing in it', 'nothing', 'This message can’t be forwarded.'],

  // --- recording and dictating (voice.js, dictate.js) ---
  'no-microphone': ['macOS doesn’t let Corvy listen', 'click Open System Settings', 'Allow Corvy to use the microphone, then try again.'],
  'microphone-failed': ['the microphone doesn’t start', 'do it again', 'The microphone didn’t work. Try again.'],
  'no-model': ['you dictate, and what it takes was never loaded', 'click Open the setting', 'To dictate, turn on “Write down voice messages”.'],
  'too-short': ['you let go at once', 'press twice', 'Too short. Press once to start, once to stop.'],
  'ended-gone': ['the microphone was taken out', 'record the rest', 'The recording stopped: the microphone was disconnected.'],
  'ended-silent': ['the microphone gives no sound', 'choose another one', 'No sound from the microphone. Choose another one in System Settings under Sound.'],
  'ended-locked': ['the screen was locked while you recorded', 'record the rest', 'The recording stopped when the screen was locked.'],
  'ended-slept': ['the Mac went to sleep while you recorded', 'record the rest', 'The recording stopped when the Mac went to sleep.'],
  'ended-long': ['it is as long as the network takes', 'record the rest', 'The recording stopped. It is as long as this chat allows.'],
  'ended-ten': ['you dictated for ten minutes', 'dictate the rest', 'The recording stopped. You can dictate for ten minutes at once.'],
  'no-words': ['nothing was understood', 'check the microphone', 'No words were heard. Check your microphone in System Settings under Sound.'],
  'recording-gone': ['a recording isn’t there any more', 'record it again', 'The recording is gone. Record it again.'],
  'recording-failed': ['a recording can’t be kept or made into a message', 'record it again', 'The recording didn’t work. Record it again.'],
  'takes-no-voice': ['a voice message for a chat that takes none', 'send it elsewhere', 'This chat takes no voice messages.'],
  'not-written-down': ['what you dictated can’t be written down', 'click Try again beside it', 'That couldn’t be turned into text. Try again.'],
  'sokki-failed': ['the same, and Sokki does it on this Mac', 'open Sokki', 'Sokki couldn’t turn that into text. Open Sokki to see why.'],
  'sokki-busy': ['you dictate while Sokki records a meeting', 'wait', 'Sokki is busy with a meeting. Dictate again when it is over.'],
  'cant-dictate': ['the part that writes down what is said is missing', 'install Corvy again', 'Corvy is damaged, so you can’t dictate. Install it again.'],
  'model-disk': ['you dictate, and there was no room to load what it takes', 'make room', 'Your disk is too full to dictate. Make about 2 GB of room.'],
  'model-wifi': ['you dictate, and only a phone’s hotspot is there', 'go to a Wi-Fi', 'Dictating needs a 550 MB download. It waits for a connection without a data limit.'],
  'model-failed': ['you dictate, and what it takes couldn’t be loaded', 'check the connection', 'The download for dictating didn’t work. Check your internet connection.'],
  'model-loading': ['you dictate while what it takes is being loaded', 'wait', 'You can dictate in a moment: {have} of {all} MB are loaded.'],
  'dictated-in': ['you left a chat before what you dictated was written down', 'open that chat', '{chat}: The text you dictated is ready to send.'],
  'dictation-failed-in': ['the same, and it didn’t work', 'open that chat', '{chat}: Your dictation couldn’t be turned into text. Open the chat to try again.'],
  'voice-waits': ['Corvy was quit before you sent a voice message', 'open that chat', '{chats}: Your voice message isn’t sent yet. Open the chat to send it.'],
  'recording-left': ['a recording was never sent, and nobody knows for which chat it was', 'click Show in Finder', 'A voice message you recorded was never sent.'],
  'recordings-left': ['the same with several', 'click Show in Finder', '{n} voice messages you recorded were never sent.'],

  // --- reactions and votes (react.js, polls.js) ---
  'reaction-failed-in': ['a reaction in another chat didn’t arrive', 'open that chat', '{chat}: Your reaction wasn’t sent. {why}'],
  'vote-failed-in': ['a vote in another chat didn’t arrive', 'open that chat', '{chat}: Your vote wasn’t sent. {why}'],
  'maybe-failed-in': ['the same for both, and nobody knows', 'look on your phone', '{chat}: {why}'],
  'poll-over': ['you vote in a poll that has just ended', 'nothing', 'This poll has ended.'],
  'no-emoji': ['you typed a word as a reaction', 'type an emoji', 'That isn’t an emoji.'],
  'takes-no-reactions': ['a reaction for a chat that takes none', 'nothing', 'This chat takes no reactions.'],
  'not-this-reaction': ['the network has only some emoji', 'take another one', 'This chat doesn’t take {emoji}.'],
  'reaction-lost': ['the network didn’t take a reaction', 'do it again', 'Your {emoji} wasn’t sent.'],
  'reaction-maybe-lost': ['the same, and nobody knows', 'look on your phone', 'Your {emoji} may not have been sent. Check on your phone.'],
  'reaction-stays': ['the network didn’t take a reaction back', 'do it again', 'Your {emoji} wasn’t taken back.'],
  'reaction-may-stay': ['the same, and nobody knows', 'look on your phone', 'Your {emoji} may still be there. Check on your phone.'],
  'no-more-reactions': ['you gave as many as one person may', 'take one back', 'You can only give {most} reactions to a message here.'],
  'message-gone': ['the message was deleted meanwhile', 'nothing', 'That message was deleted.'],
  'may-not-be-there': ['a reaction to a message of yours that may not have been sent', 'send it again first', 'This message may not have been sent, so you can’t react to it.'],
  'not-running': ['a network doesn’t answer', 'do it again', '{net} isn’t connected right now. Try again in a moment.'],
  'connect-first': ['you react, and the network has logged this Mac out', 'connect it', '{net} is logged out. Connect it again first.'],

  // --- what a program or a command changed (settings.js, programs.js) ---
  'by-program': ['another program changed a setting', 'undo or keep it', '“{by}” changed this {when}.'],
  'by-command': ['a command changed a setting', 'undo or keep it', 'You or an agent changed this {when}.'],
  'for-a-while': ['a chat was open to agents for a time and isn’t any more', 'know it', 'From {from} to {to}.'],
  'answer-not-saved': ['you allowed a program or not, and it didn’t work', 'do it again', 'Your answer wasn’t saved, so “{name}” still can’t send anything. {why}'],
  'not-stopped': ['you stopped a program, and it didn’t work', 'do it again', '“{name}” wasn’t stopped and can still send messages as you. {why}'],
  'asked-again': ['a program asked anew while you answered', 'answer again', 'Your answer came too late. “{name}” has asked again.'],
  'program-asks': ['a program asked, and you haven’t answered', 'allow it or not', 'Wants to be allowed. Asked {when}.'],
  'program-yes': ['you allowed it', 'stop it', 'Allowed {when}.'],
  'program-no': ['you said no', 'allow it after all', 'You said no {when}.'],
  'program-ended': ['you stopped it', 'nothing', 'Stopped {when}.'],
  'program-ended-left': ['you stopped it, and it hadn’t sent everything yet', 'send or delete that in the chats', 'Stopped {when}. Some of its messages weren’t sent. Send or delete them in your chats.'],
  'what-they-sent': ['a program was ever allowed', 'click Show', 'Every message that another program sent as you.'],
  'nothing-yet': ['they sent nothing', 'nothing', 'Nothing yet.'],

  // --- in the settings (settings.js) ---
  'not-saved': ['you clicked a switch, and it didn’t work', 'do it again', 'Not saved. It is still {is}. {why}'],
  'saved-but': ['the same, and only a part of it failed', 'do it again', 'It is {is}, but not all of it worked. Try again.'],
  'maps-stay': ['you turned maps off, and those on this Mac can’t be deleted', 'do it again', 'It is off, but the maps on this Mac couldn’t be deleted.'],
  'settings-broken': ['the file with the settings is broken', 'delete it', 'Your settings can’t be read, so most of them are off. Delete this file to start again: {file}'],
  'access-broken': ['the file that says what agents may see is broken', 'repair it', 'Agents see nothing until this file can be read again: {file}'],
  'settings-failed': ['the settings can’t be read', 'open Corvy again', 'The settings can’t be opened right now. Quit Corvy and open it again.'],
  'go-on-there': ['a window to log in is open', 'log in there', 'Go on in the window that opened.'],
  'was-connected': ['a network was removed', 'nothing', 'Not connected any more. Its chats stay.'],
  'not-answering': ['a network has just started, or hangs', 'wait', 'Not connected right now. It tries again by itself.'],
  'no-agents-here': ['a network is connected and kept from agents', 'nothing', 'Connected. Agents can’t see it.'],
  'no-new-messages': ['a network has logged this Mac out', 'click Connect', 'Logged out. New messages don’t arrive.'],
  'kept-one': ['one chat is kept from agents', 'nothing', 'One more chat is kept from agents on its own, whatever is set here.'],
  'kept-many': ['some chats are kept from agents', 'nothing', '{n} more chats are kept from agents on their own, whatever is set here.'],
  'sokki': ['Sokki isn’t on this Mac', 'get it, or not', 'A free app from the makers of this one. It writes down what is said, on this Mac. It adds:'],
  'sokki-sorts': ['the same', 'get it, or not', 'New chats sorted into Work and Private.'],
  'sokki-tidies': ['the same', 'get it, or not', 'Long voice messages as clean text, in paragraphs.'],
  'sokki-dictates': ['the same', 'get it, or not', 'Dictating in every other app.'],
  'sokki-size': ['the same', 'get it, or not', 'Opens sokki.org. Sokki downloads 1 GB, or 6 GB for all three.'],
  'sokki-size-small': ['the same, on a Mac with too little memory for the first two', 'get it, or not', 'Opens sokki.org. Sokki downloads 1 GB.'],
  'command-ready': ['the command corvy works', 'ask an agent, or type it', 'Your agents can change {what} too. Ask them, or type it yourself.'],
  'command-missing': ['the command corvy isn’t there', 'click Set up', 'Your agents can change {what} too, once the command corvy is set up.'],
  'command-unfound': ['the command corvy is there, but Terminal doesn’t look for it there', 'click Add it to the PATH', 'Terminal doesn’t find the command corvy yet.'],
  'command-unfound-by-hand': ['the same, with a shell Corvy doesn’t know', 'do it by hand', 'Terminal doesn’t find the command corvy yet. Add ~/.local/bin to your PATH.'],
  'command-taken': ['another program has that name', 'remove that one', 'Another program is called corvy too: {by}. Remove it to use this one.'],
  'command-failed': ['you clicked Set up', 'click Try again', 'The command corvy couldn’t be set up.'],
  'command-there': ['the page doesn’t know yet', 'nothing', 'Your agents can change {what} too, with the command corvy.'],

  // --- who is typing, below the name of the chat and in the list (typing.js) ---
  'typing': ['somebody is typing, in a chat with one person or nobody knows who', 'wait for what they write', 'typing…'],
  'typing-one': ['somebody is typing in a group', 'wait for what they write', '{who} is typing…'],
  'typing-two': ['two are typing in a group', 'wait for what they write', '{one} and {other} are typing…'],
  'typing-more': ['more than two are typing in a group', 'wait for what they write', '{n} people are typing…'],

  // --- the same line, on WhatsApp, unless you turned it off (online.js) ---
  'online': ['the person in the open chat is on WhatsApp right now', 'write, they may answer at once', 'online'],
  'last-seen': ['they aren’t, and show since when', 'don’t expect an answer yet', 'last seen {day} at {clock}'],

  // --- in the chat (things.js, map.js, viewer.js, location.js) ---
  'map-failed': ['a map couldn’t be loaded', 'check the connection', 'The map couldn’t be loaded.'],
  'map-loading': ['a map is being loaded', 'wait', 'Loading the map…'],
  'votes-missing': ['a poll that is older than the copy of its chat', 'look there', 'There may be more votes on your phone.'],
  'cant-play': ['you opened a video that WebKit can’t play', 'save it', 'This video can’t be played here. Save it to open it in another app.'],
  'cant-show': ['you opened a picture that is broken', 'save it', 'This picture can’t be shown.'],
  'place-was': ['a live location', 'follow it on the phone', '{who} here {when}. {follow}'],
  'follow': ['a live location that may still be shared', 'look there', 'Follow it in {net} on your phone.'],
  'refused': ['the network didn’t take a message of yours', 'send it again', '⚠️ Your message wasn’t sent. {why}'],
  'refused-large': ['the same, and the network says so', 'send a smaller file', 'The file is too large for this chat.'],
  'refused-long': ['the same, and the network says so', 'send a shorter one', 'It is too long for this chat.'],
  'refused-closed': ['the same, and only some may write there', 'write somewhere else', 'You can’t write in this chat.'],
  'refused-login': ['the same, and the account was logged out', 'connect it, then send it again', 'You were logged out.'],
  'refused-offline': ['the same, and the network couldn’t be reached', 'send it again', 'There was no connection.'],
  'unsure': ['the network gave no answer', 'look on your phone', 'This may not have been sent. Look on your phone.'],
  'maybe-refused': ['the network gave no answer', 'look on your phone', '⚠️ Your message may not have been sent. Look on your phone.'],
  'getting-words': ['what was heard is being fetched', 'wait', 'Getting the words…'],
  'getting-files': ['another app still hands over the files', 'wait, or stop it', 'Getting the files…'],
  'preparing': ['a file is made ready', 'wait, or take it away', 'Preparing… {percent}'],
  'waiting-for-microphone': ['macOS asks whether Corvy may listen', 'answer it', 'Waiting for the microphone…'],
  'writing-down': ['what you dictated is being written down', 'wait', 'Writing down what you said…'],
  'writing-down-first': ['the same, and you pressed ↩ meanwhile', 'wait, then press it again', 'Not sent yet: your words are still being written down…'],
};

// All that a program can do once it is allowed (crates/inbox/src/door): nothing may be
// missing here.
const MAY = 'mark chats as read, mute them or take them off your list, open pictures and files, and change settings';

// Questions about something that can't be taken back, or that gives others power: all that
// happens then stands there, so they may be longer.
const QUESTIONS = {
  'may-it': ['another program asks', 'allow it or not', 'Let “{name}” send messages as you?'],
  'delete-all': ['you chose Delete Everything from This Mac', 'delete it, or cancel', 'Your chats, pictures and settings on this Mac go to the Trash, and every account is logged out. The chats on your phone stay, but older messages may not come back here.'],
  'may-write': ['another program asks', 'allow it or not', `Without asking again, it could send in every chat, ${MAY}. Only allow it if you just set it up yourself.`],
  'may-write-instead': ['the same, and one of that name may already', 'allow it or not', `You already allowed a “{name}”. This one would replace it. Without asking again, it could send in every chat, ${MAY}. Only allow it if you just set it up yourself.`],
  'programs-may': ['in the settings, above the programs', 'stop one', `A program you allow can send in every chat as you, ${MAY}. Only you decide this: your agents can’t.`],
};

// What Rust says when the command line, or a program, says the same: those sentences stand
// there. Here is which of the window's stands for it. '' is for what nobody has to know.
const SAID_ELSEWHERE = {
  'macOS doesn\'t let Corvy work in the background. Turn Corvy on in System Settings → General → Login Items & Extensions, then try again.': 'not-allowed',
  'Move Corvy to your Applications folder first; it is open from {where}.': 'move-first',
  'Nothing new arrives here: Corvy works in the background only from your Applications folder. Move it there and open it again.': 'move-first',
  '{path} is another app. Give it another name or put it somewhere else, then try again.': 'another-app',
  'Corvy can\'t get at your chats on this Mac, because their password is missing or wrong. Nothing is lost: put {file} back from a backup, then try again.': 'password-missing',
  'Corvy is being set up already': 'getting-ready-already',
  'An account is being connected right now. Try again when that is done.': 'log-in-first',
  'Corvy was deleted from this Mac. Open the app to set it up again.': 'open-again',
  'The app could not take over what runs on this Mac: the disk is nearly full ({free} MB are free, it takes {needs}). Everything goes on as before.': 'room-needed',
  'the disk is nearly full ({free} MB are free, it takes {needs}). Nothing is lost. Make room, then open Corvy again': 'room-needed',
  'the disk is nearly full ({free} MB are free, it takes {needs}). Nothing is lost. Make room, then open Corvy again. {where}': 'room-needed',
  'The app could not take over what runs on this Mac: not everything is running there ({names}). Everything goes on as before.': runs,
  'The app could not take over what runs on this Mac: {why}. Everything goes on as before.': '',
  '{names} did not start. Nothing is lost, and a newer version of Corvy may put it right': runs,
  '{names} did not start. Nothing is lost, and a newer version of Corvy may put it right. {where}': runs,
  '{names} did not start after Corvy was updated. Nothing is lost, but nothing new arrives there. A newer version may put that right.': runs,
  '{names} did not start after Corvy was updated. Nothing new arrives. A newer version may put that right.': runs,

  'This copy of Corvy isn\'t complete: its server and its bridges are missing. What runs goes on until the next restart of the Mac. Install the whole app again.': 'incomplete',
  '{part} is missing in {where}': 'incomplete',

  'macOS doesn’t let Corvy read “{name}”.': 'not-allowed-file',
  '“{name}” isn’t there any more.': 'gone-file',
  '“{name}” is a folder. Compress it first, then send that file.': 'a-folder',
  '“{name}” is not a file.': 'not-a-file',
  '“{name}” is empty.': 'empty-file',
  '“{name}” can’t be read: {why}.': 'unreadable-file',
  '“{name}” can’t be sent: this Mac’s disk is full.': 'no-room',
  '“{name}” couldn’t be added. Try again.': 'not-prepared',
  'This voice message couldn’t be added. Try again.': 'voice-not-prepared',
  '“{name}” was changed just now. Add it again.': 'changed-file',
  'This chat doesn’t take files like “{name}”.': 'not-this-kind',
  '“{name}” has several pages. Save it as a PDF, or compress it to send it as it is.': 'many-pages',
  '“{name}” is too long: even made small, it is larger than {most}.': 'too-long',
  '“{name}” can’t be read as a {what}. To send it as it is, compress it first.': 'broken-file',
  '“{name}” is too large: {size}, and this chat takes {most}.': 'too-large',
  '“{name}” isn’t on this Mac any more': 'gone-file',
  'The voice message isn’t on this Mac any more': 'recording-gone',
  'This chat takes no files.': 'takes-no-files',
  'This chat takes no files any more': 'takes-no-files',
  'The file was taken away.': 'file-gone',
  'The file isn’t there any more.': 'file-gone',
  'That file belongs to another chat.': 'file-gone',
  'That file is being sent already.': 'file-gone',
  '“{name}” can’t be fetched: {why}.': 'file-not-loaded',
  'the file isn\'t on this Mac ({code})': 'not-on-this-mac',
  'the file is larger than {most} MB': 'too-large-here',

  'That message isn’t here any more.': 'message-gone',
  'That message was deleted.': 'message-gone',
  'That isn’t on this Mac, so it can’t be forwarded.': 'forward-absent',
  'That was meant to be seen once, so it can’t be forwarded.': 'forward-once',
  'This sticker only works in WhatsApp, so it can’t be forwarded.': 'forward-moves',

  'The recording can’t be read: {why}.': 'recording-failed',
  'The voice message can’t be made ready: {why}.': 'recording-failed',
  'It was too short to keep.': 'too-short',
  'This chat takes no voice messages.': 'takes-no-voice',

  'The Mac slept before {what}.': 'slept',
  'Corvy was closed before its files were here.': 'files-late-closed',
  'Corvy was closed before {what}.': 'closed',
  'Corvy was set up anew before the answer came.': 'closed',
  '“{name}” was still being prepared when Corvy was closed.': 'file-late',
  '“{by}” may no longer send messages as you.': 'program-stopped',
  'It is on its way already.': 'too-late',
  'It has been sent already.': 'too-late',
  'Corvy can’t write anything down right now. Try again in a moment.': 'cant-save-now',

  'Corvy’s server isn’t running right now.': 'down',
  '{net} isn’t running right now': 'not-running',
  '{net} is still connecting': 'not-running',
  '{net} is logged out. Connect it again first': 'connect-first',
  'that is not an emoji': 'no-emoji',
  'this chat takes no reactions': 'takes-no-reactions',
  'this chat doesn’t take {emoji}': 'not-this-reaction',
  'this chat takes {most} reactions from you on one message': 'no-more-reactions',
  'this message may not have arrived, so there is nothing to react to': 'may-not-be-there',
  'the message was deleted': 'message-gone',
  'no such message in this chat': 'message-gone',

  '⚠️ Your {emoji} didn’t arrive: {why}': 'reaction-lost',
  '⚠️ Your {emoji} didn’t arrive': 'reaction-lost',
  '⚠️ Your {emoji} may not have arrived: {why}': 'reaction-maybe-lost',
  '⚠️ Your {emoji} may not have arrived': 'reaction-maybe-lost',
  '⚠️ Your {emoji} wasn’t taken back: {why}': 'reaction-stays',
  '⚠️ Your {emoji} wasn’t taken back': 'reaction-stays',
  '⚠️ Your {emoji} may not have been taken back: {why}': 'reaction-may-stay',
  '⚠️ Your {emoji} may not have been taken back': 'reaction-may-stay',

  '{file} can\'t be read. Move it away to go back to the usual settings: {why}. Until then voice messages and pictures aren’t read, new chats aren’t sorted, and places have no map.': 'settings-broken',
  '{file} can\'t be read, so it is unknown what agents may see: {why}. Until then they see nothing.': 'access-broken',
  'the maps on this Mac could not be deleted: {why}': 'maps-stay',

  'a space needs a name of at most {most} characters': 'name-too-long',
  'there is a space “{name}” already': 'space-there',
  '“{name}” is still called {id} by agents; take another name': 'space-known',
  '“{name}” was deleted; make it again instead': 'space-was-there',
  '“{name}” was deleted, and could not come back with its chats any more; make it again, or take another name': 'space-was-there',
};
// A network has a name people know; the parts that hold all of them don't.
function runs({ names }) { return /the store for your chats|the search/.test(names) ? 'services-down' : 'not-arriving-from'; }

// A sentence of the window. `title`: what was behind it, for the hint. It is text wherever
// text goes.
class Words {
  constructor(id, values = {}) {
    const [, , text] = WORDS[id] || QUESTIONS[id] || ['', '', ''];
    this.id = id;
    this.text = text.replace(/\{(\w+)\}/g, (_, name) => values[name] ?? '').trim();
    this.title = Object.values(values).find((v) => v instanceof Words && v.title)?.title;
  }
  toString() { return this.text; }
  toJSON() { return this.text; }
}
const words = (id, values) => new Words(id, values);

const ELSEWHERE = Object.entries(SAID_ELSEWHERE).map(([says, id]) => [
  new RegExp('^' + says.replace(/\.$/, '').replace(/[.*+?^$()|[\]\\]/g, '\\$&').replace(/\{(\w+)\}/g, '(?<$1>.+?)') + '(?:\\. Try again in a moment)?\\.?$', 's'), id]);
const FULL = /no space left|os error 28|disk is full/i;

// What to say about something that failed. Rust gives one of the names above, or
// {"no": name, …} with what is put in and `because`, what was behind it; or one of the
// sentences of SAID_ELSEWHERE. Anything else means nothing to who reads it: then `or` says it,
// with `put` in it, and the reason is in the hint and in ~/Library/Logs/local-inbox/window.log.
// `or` is '' where it has been said already that something failed.
const noted = new Set();
function why(e, or = 'failed', put = {}) {
  if (e instanceof Words) return e;
  const said = String(e), bridge = fromBridge(said);
  if (bridge) return bridge;
  let id = said, values = {};
  if (said.startsWith('{')) try { ({ no: id, ...values } = JSON.parse(said)); } catch { /* it was none */ }
  if (!Object.hasOwn(WORDS, id)) {
    const [pattern, known] = ELSEWHERE.find(([pattern]) => pattern.test(said)) || [];
    values = pattern ? { ...pattern.exec(said).groups } : { because: said };
    id = typeof known === 'function' ? known(values) : known ?? or;
  }
  if (FULL.test(values.because || values.why)) id = 'disk-full';
  const out = words(id, { ...put, ...values });
  out.title = values.because || values.why;
  if ((out.title || !out.text) && !noted.has(said)) {
    noted.add(said);
    invoke('note_down', { what: said }).catch(() => {});
  }
  return out;
}

// What a bridge writes into the chat if the network didn't take something: whether that is
// sure, the reason, which of ours it is, and whether the same would be refused again. Null if
// it is about something else.
const REASONS = [
  [/too large/i, 'refused-large', true],
  [/(?<!took )too long/i, 'refused-long', true],
  [/permission to do that|only (community )?admins|have access to this|is archived/i, 'refused-closed', true],
  [/supported|not support/i, '', true],
  [/not logged in|logged out|^log in to|relogin|log in again/i, 'refused-login'],
  [/not connected to/i, 'refused-offline'],
];
// Only with one of these it is sure that the network hasn't got it, whatever the bridge says:
// the same list, and why, as NEVER_WENT in marks.rs.
const NEVER_WENT = [
  'not connected to ', 're not logged in', 'relogin', 'log in again', 'logged out of signal', 'log in to facebook again',
  'too large', 'too long', 'supported', 'not support', 'failed to convert ', 'failed to prepare ', 'failed to download media', 'failed to reupload media',
  'only admins can ', 'only community admins can ', 'permission to do that in this signal group',
  'access to this slack channel', 'this slack channel is archived', 'permission to do that on slack', 'rate limited by slack',
];
function refusal(text) {
  const [, sure, because = ''] = /^⚠️ Your message (was not|may not have been) bridged(?:: (.*))?$/s.exec(text || '') || [];
  if (!sure) return null;
  const [, known = '', lasts = false] = REASONS.find(([like]) => like.test(because)) || [];
  return { sure: sure === 'was not' && NEVER_WENT.some((why) => because.toLowerCase().includes(why)), because, known, lasts };
}
// The same in the words of the window.
function fromBridge(text) {
  const said = refusal(text);
  if (!said) return null;
  const out = words(said.sure ? 'refused' : 'maybe-refused', { why: words(said.known) });
  out.title = said.because;
  return out;
}
