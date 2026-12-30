# Changelog

## 2.0.0

- Say what you want in your own words, in English or Vietnamese: "1600 wide, jpg, under 300 KB" or "bỏ 10 giây đầu, 720p, dưới 10 MB". The search box in the window turns the sentence into steps and shows them; Enter runs them. A word that is not understood is named and nothing runs until you say so. There is no AI model and no network behind it. On 200 sentences written by someone who had not seen the word list, 153 were right, 45 were asked about and 2 were wrong.
- Steps you typed can be kept as a recipe with one click.
- The terminal: `rotae do "under 10 MB, 720p" talk.mp4` does the work and prints the paths of the new files, `rotae plan` only says what the steps would be. Both work in PowerShell, cmd, scripts and pipes, on Windows, Linux and the Mac.
- Fit size for pictures (200 KB, 500 KB, 1 MB, 2 MB or your own) and for PDFs. A picture keeps its size in pixels as long as the quality allows. In a PDF only the pictures get lighter; text stays text.
- One megabyte is 1,000,000 bytes everywhere now, as upload forms count it. Before, "8 MB" could come out at up to 8.39 million bytes.
- Exact sizes: "1600 wide", "720p", "fit into 800x600". Pages: "keep pages 1-3, 7", "remove the last page". Times: "keep the last 10 seconds", "cut off the first half minute".
- Put a subtitle file (.srt, .vtt, .ass) into the picture of a video.
- A moving GIF stays moving when it is resized, compressed or made to fit a size, and can become an MP4. Before, these actions refused it.
- On Windows, the windows that wait in the background give their memory back. After a minute without use Rotae keeps about 35 MB in memory where it kept about 96 MB; the wheel still opens in under 40 milliseconds. Measured on one PC.
- A video or sound file that already fits the limit is left alone and says so, instead of being made worse.

## 1.6.1

- Zip and Extract work with names in every script. On a Windows set to English (or any language without the letters in question), zipping a file called "Báo cáo.txt", unpacking an archive with such a name inside, or converting a Word document in such a folder failed.
- Zipping videos, photos, music and other packed files is many times faster: they are stored as they are instead of being squeezed a second time for nothing. Zip shows its progress.
- Compress never leaves a copy that is larger than the original. When a picture, video or sound file is already as small as it gets, it says so, and a recipe goes on with the original.
- Watched folders: a new file is noticed again when it has the name of an earlier one that was moved away, and a recipe no longer runs on files of a batch that is still being worked on.
- Files opened from the right-click menu all arrive in the window, also when Windows hands over many of them slowly.
- An update waits for a running action before it installs.
- Rename: {date} is the date where you are, not the date in Greenwich.
- A failed add-on download says why under its line.
- Uninstalling on Windows also removes the entries in the right-click menu.

## 1.6.0

- Rotae for Mac has the Clean window. It lists what a picture, PDF, Office, video or audio file gives away, covers areas of pictures and PDFs, looks for the covered words on the other pages, and keeps the copy only when the second look at it finds nothing you chose to remove. It is the same engine as on Windows and Linux. Faces and the text in a picture are found by macOS itself, so nothing more is downloaded.
- On the Mac, several files dropped on Clean are cleaned at once. Pictures of other kinds (HEIC, TIFF) keep Remove info, which takes out their hidden details.
- Every text of the Clean window is there in Vietnamese now; parts of it were still English.
- On the Mac, a PDF with a password says so and names Unlock, instead of giving advice on choosing a password.

## 1.5.0

- Covering parts of a PDF and the Clean window are in the Windows and Linux app. The Mac app does not have them yet; what was called Clean there only takes out a picture's or document's hidden details and is now called Remove info.
- Cover parts of a PDF: a page with a box becomes a picture with the black boxes burnt into it. Nothing else of that page is in the copy, so neither the covered words nor their fonts, outlines, links or comments can be got back. The picture is made at 200 dots per inch (fewer on a page longer than 45 inches, or on one that gives its size in larger units than usual) and stored without loss, in black and white or grey where the page has no colour. The words on such a page cannot be searched or copied any more.
- Every other page stays text, unless something it uses lies under a box on a covered page: the same scan, form, drawing, pattern, mask, stamp or page content, also when the file holds it twice under two numbers. Then that page becomes a picture too, and the result names it as a page to look at, because what you covered may still be seen on it. A logo or a header that no box touches changes nothing. When Clean cannot tell, the page becomes a picture.
- What is recognised, and what is not: a picture on another page counts as the same one when it is stored the same way, has the same dots or is a smaller copy, also inside a stamp, a pattern or a mask. A drawing counts when it is repeated unchanged. A copy that is turned, mirrored, stretched, cropped, given a wider edge, made pure black and white or much brighter, and a drawing in another size, may be missed. Look at the other pages before you pass the copy on; the window and the result say so too.
- A font that a covered page and another page share is cut down to the letters that are still shown. Where that cannot be done, the pages that use it become pictures.
- A covered word that can be read at another place is offered to you, never removed silently. The window says which words it looked for and at how many places they stand, also when there are none, when the search failed or took too long, and which pages have no text that can be read. The places are grouped by word: go to one, cover one word everywhere, or cover all. Words split at the end of a line, words with a short ending ("Rosenbergs", "Rosenberg's"), both ways of writing Vietnamese tone marks, and Chinese, Japanese and Korean text are found; a covered word of one letter and the commonest little words in English and Vietnamese are not looked for. A covered picture or drawing that stands on another page too is offered in the same way when its place there is known. Words in a picture or a scan are not found.
- When a covered word stands where nobody can see it (outside the page, under a drawing, cut off, in letters that are not painted, or inside a pattern or a mask), that page becomes a picture, and the result says so.
- "Turn every page into a picture" is the safest choice, off unless you ask for it: nothing of the old file is left in the copy but what can be seen. It works with and without boxes.
- When the name of the file holds a covered word, the window says so before you save, because the copy keeps that name.
- Every sentence with which Clean refuses a file or tells what became of it, and every name of an area, is there in Vietnamese.
- What the copy does not take along: form fields and comments (what they show is part of the page), bookmarks, tags, attachments, scripts, signatures, the names of layers, the details of the document, and a password against printing or copying. Links stay on the pages that stay text; a link with a covered word in its address and a link that leads to another file or a program are taken out.
- Before a copy is kept, the finished file is read again from the disk by two readers and compared with the original: a covered page has to be one picture and nothing else, no page content, form or picture that lay under a box may be anywhere in the file, and every other page has to look and read as before, with the same size, turn and links. A page that fails becomes a picture, and when that does not help there is no copy.
- The result names the pages that became pictures and says why, for each reason.
- What a cover can still tell: a black bar is as wide as what it covers, so the space it takes shows. With "Cover whole lines" the bar goes from edge to edge of the page, also on a turned page, and hides that. A covered text that is cut out differently on another page, for example a scan cut into other pieces, is not recognised there.
- A PDF that needs a password to open is refused, and so is one whose parts unpack to more than 1 GiB (256 MiB in one piece), that has more than 1.2 million drawing instructions on a page or 10 million in all, or more than 1.2 million letters on a page or 60 million in all. A PDF whose pages or page sizes are read in two ways is refused as well, and so is one that takes too long (100 seconds, a quarter of a second for each page and three seconds for each page that becomes a picture).
- How it was tested: 1,228 made PDFs. 123 groups of them differ only in the covered word, and in every group the pages that stay text are equal byte for byte. Three readers looked for the covered words in the unpacked copies and found them only where they can be seen on another page and are offered to you. 52 of the files gave no copy: broken, locked with a password, or made to hang or mislead a reader. 2,700 more were damaged at random: no crash, no hang, and covered words only where they can be seen. 101 public test files of other PDF readers, covered once over a word and once over whole lines: 98 copies each, 3 files refused because they cannot be opened or their index is incomplete. A scan of 100 pages at 300 dots per inch with one box takes about 15 seconds, a report of 500 pages with one box about 25.
- The Clean window lists the areas it found (faces, text, codes) and the ones you added, each with a name that says what it looks like. You can move, resize (Alt with the arrow keys, or the corner), remove and add areas from the keyboard or the mouse, and the list is there to jump to any area when there are many. After the scan the window says what it found and asks you to look through the whole picture yourself, because it can miss things and can box things that are not private.
- Word: when a tracked change deletes a paragraph break, the clean copy now joins the two paragraphs, as accepting the change does. Checked against LibreOffice's own accept on 20 documents with tracked changes: 19 give the same text and the same number of paragraphs (before: 16).
- A number in a picture that passes the card checksum and has a word like "part", "order", "serial" or "mã hàng" in front of it (and no word that names a card) is shown as "Looks like a payment card number" instead of stating it is one.
- Clean reads the text in a picture (PNG, JPEG, WebP) with two small models of the AI add-on (PP-OCRv5, Apache-2.0, 12.9 MB together; the add-on is downloaded again to get them) and a second reader for Vietnamese that is part of the program (8 MB) and offers a cover box on every card number, IBAN, e-mail, phone number, Vietnamese ID number and key it finds. A number read with a wrong letter (O for 0, I for 1) is still found and is called "looks like". After saving, the copy is read again and the number of private items still readable is shown. The window says what was read and that reading can miss text; it does not say the picture is safe. Texts that were read are not stored or logged. Measured on 140 generated pictures (7 typefaces, none are photographs): 0.05 wrong characters in 100 in English and 4.96 in 100 in Vietnamese (the first reader alone: 0.07 and 16.2).
- Clean also finds numbers and passwords that a word next to them names ("Phone", "SSN", "CCCD", "Số tài khoản", "Mật khẩu wifi"), also when the tone marks are missing or one letter of the word is wrong, and searches both readings of every line. Measured on 1,200 generated pictures (600 with one invented private item in a natural English or Vietnamese sentence, 600 harmless look-alikes such as order numbers, dates, ISBN, hashes and part numbers): the item was covered in 300 of 300 English and 292 of 300 Vietnamese pictures; 23 of the 300 harmless English pictures were wrongly flagged (a 16-digit part number that passes the card checksum) and none of the Vietnamese ones. Names and addresses written in words are not found.
- The wheel no longer sticks. Rotae now learns what you drag from the drag itself (the wheel's window is a drop target), instead of asking Explorer afterwards, and the wheel closes by itself, whatever happens: when you let go, press Escape, leave it for a while, when no file is being dragged, after 45 seconds at most, or when the system says the button is up even though the mouse hook did not hear it. Number keys 1-8 are given back to the other programs the moment the wheel closes. The mouse hook is checked every second and installed again if Windows silently dropped it.
- A drop on the wheel never moves, copies or deletes the dragged files by itself.
- "Only Explorer" in the tray now really decides: switch it off and a Shift + drag of files from any program opens the wheel.
- Translate and Summarize are removed: they sent your text to a cloud service, which does not fit "everything runs on your PC". The saved API key is deleted from the settings file (from the desktop keyring on Linux, from the keychain on a Mac) the first time this version starts; folder watches that ran them are dropped. Local translation is planned. On a Mac with Apple Intelligence the summaries and translations made on the Mac itself stay.
- Unpacking an archive is stopped, and what it wrote removed, when it would grow past 200 times its own size (between 1 and 64 GB) or hold more than 200,000 files.
- FFmpeg comes from a fixed release (9.1) with its SHA-256 written in the program, like the other add-ons, instead of "the latest build" with a checksum from the same place.
- Ctrl+Space (Quick look) is taken only when the file list itself has the keyboard in Explorer or on the desktop; in the rename box, the address bar, the search box or any dialog the key goes through to the program.
- Ctrl+Shift+Space in File Explorer opens the list of everything Rotae can do with the selected files, searchable, with no dragging. Every action in it can be reached with the keyboard and has a name a screen reader reads.
- The wheel is tidier: Hash and Copy path became one Copy wedge; for video, Compress, Resize and Fit size became one Make smaller wedge; Real type and Signature became one Check wedge. Flip, Base64, Colours, Contact sheet, To SVG and Strings only appear under More. What you pinned, hid and used in 1.4.1 moves to the merged wedges by itself; your recipes and commands are untouched.
- Compress for PDF now repacks the file (object streams, best compression, unused parts dropped) instead of redrawing every page as a picture: text stays text and the file is never larger. Pictures inside are not shrunk; that is not done yet. It needs the qpdf add-on.
- Shred says what it can and cannot do: on an SSD, in a synced folder (OneDrive, Dropbox) or with backups, other copies of the file may remain.
- Screens with different sizes and scales side by side: the wheel opens on the screen the pointer is on (a pointer in the gap between screens counts as the nearest one) and never hangs over onto a screen with another scale. When the picture of the screen behind the wheel comes back black (protected video, HDR), the wheel uses plain glass.
- Checks: cargo deny (licences, sources, advisories) runs in CI, front-end packages are pinned to exact versions, and a new workflow adds a software bill of materials and a build provenance statement to a release (written, not run yet).

- Clean is a new kind of wedge: it shows what a file gives away and writes a clean copy, then reads the copy again and keeps it only if none of what you asked to remove is still in it. Pictures (JPEG, PNG, WebP): position, camera, owner, times, software, previews, extended information, captions and data hidden after the picture, removed without re-encoding, so the pixels stay exactly the same (only the turning of the picture is kept). PDF: author and program, extended information, attachments, scripts, comments and markup, page previews and earlier saves kept inside the file. Word, Excel and PowerPoint: author, company, editing time, previews, custom properties, comments, tracked changes (accepted) and hidden sheets (deleted, so formulas that used them show errors). Sound and video: every tag, cover picture and chapter, streams copied without re-encoding. Content Credentials (C2PA) are shown and kept unless you ask to remove them; when the picture itself is changed they are always removed, because their signature would no longer fit. Pictures inside PDF and Office files lose their position and camera details too. Also removed: your own PDF fields, extended information and editing-program data on every object, Office hidden data blocks, printer settings, editing session marks and the list of sheet names; the text of a hidden Excel sheet goes with the sheet. PDF drawings, stamps and typed notes are counted and removed unless you tick "Keep drawings, stamps and notes". Not removed, only shown: hidden PDF layers and layer names, text under a drawn shape or drawn invisible, bookmarks, filled forms, signatures (cleaning ends their validity), links to files on a computer, embedded Office objects, hidden Word text and slides, Excel cell notes, PowerPoint speaker notes, the name of a colour profile, notes the encoder left inside video data. Each window lists what was looked into and what was not. The test suite plants a unique word in every place it knows of in each format, cleans, and searches the copy with a second reader that shares no code with Clean (it opens zip parts and every compressed stream, and reads UTF-16 and hex); a word that is still there must have been listed as staying. Covering keeps the colour profile; animated pictures cannot be covered. Clean shows what it can find and never claims to have found everything.
- The Clean window (one file): the list of what the file gives away, the faces found with a box on each, and every box can be moved, resized, removed or added by hand before saving. Faces are covered solid by default; mosaic and blur are offered for faces only, with the warning that they can sometimes be partly undone. After saving, the copy is checked again for faces. Faces are found by YuNet (2023 March, MIT licence, 232,589 bytes) in the AI add-on, which replaces UltraFace; the add-on is downloaded again to get it.
- Clean, later changes: before a cleaned Word, Excel or PowerPoint file is kept it is checked for broken inner links (a reference to a part that was removed, a missing part, a part declared but absent), and a copy that has one the original did not have is refused with the reason, because Office may call such a file damaged. This fixed a real fault: 27 of 70 cleaned spreadsheets pointed their page setup at removed printer settings; the reference is now removed with it (0 of 70 after, by a checker outside the program). PDF scripts and program launches on form fields, links, annotations and pages are removed and counted, not only those on opening. Switched-off PDF layers are named in the sentence. Excel cell notes and PowerPoint speaker notes still stay by default, but a switch (shown only when the file has some, with their number) removes them. A covered WebP keeps its colour profile like JPEG and PNG.
- Fixed in Clean for PDF: a photo that is packed once more inside the file kept its place, time and notes; it loses them now, and a photo packed in a way Clean cannot read is refused with a sentence. The details of JPEG 2000 pictures are still only named, not removed.
- Fixed in Clean for PDF: a file with thousands of page groups inside each other stopped the app; it is refused with a sentence.
- Fixed in Clean for PDF: "Text under drawn shapes" was shown for every page that fills a shape after any text, so also for every covered copy. It is shown now when a shape lies over text; where that cannot be worked out, the review says so.
- Fixed: converting a picture without transparency to an icon (.ico) wrote an icon that its own decoder and some viewers refused.
- Checks: PDF Compress is tested on a real file with the qpdf add-on, the upgrade from 1.4.1 (settings with the old key, add-ons) is tested on disk, and every action the wheel offers is run on a made-up sample of each of 20 file types (291 runs) and must produce a file that opens again, or refuse with a reason.

## 1.4.1

- The add-ons (UPX, qpdf, YARA-X, capa, FLOSS) no longer fail with "no download for this system found". Rotae used to look up each one's newest version on GitHub, which answers only 60 lookups an hour for a whole home; now it knows the exact version and checksum of each.
- The install command for Windows and Linux doesn't use those lookups any more either.

## 1.4.0

- A new look for the whole app on Windows and Linux (the Mac app keeps its own). The wheel is real glass now: it bends what is on your screen behind it, and the file
  you drag stands in the middle as its own picture.
- The main window hangs on a wheel of the same glass, in front of the picture you are working on or your own desktop.
- Files are shown as their own thumbnails everywhere: activity, shelf, renaming, the progress card, PDF pages.
- The progress card is a ring around your file. Drag the finished picture from it straight into another app.
- The first start lets you try the wheel on a practice file before you use your own.
- Recipes are put together by clicking the steps; the Wheel page shows the wheel itself, and you click an action to move it.
- "Reduce transparency" swaps the glass for a plain wheel. The colour choice in the tray is gone.
- New installs start in English; Vietnamese is one click away in Settings.
- The wheel's outer ring always fits on the screen, also when you let it open at the very edge.
- PDFs show their first page as their picture.
- Fixed: making a 10-bit video (an iPhone's HDR videos) fit a size no longer fails.

## 1.3.1

- Linux: the install command now also brings speech to text, capa, FLOSS and YARA-X, so every add-on is there
  after one command.
- YAML files convert with their values as written: a postcode like `02134` stays text, a block merged with `<<` is
  merged, and a number too long for JSON no longer stops the conversion.
- Fixed: the window stayed empty for some seconds the first time it opened.
- Every library is up to date; this closes the reports against serde_json, cookie and curve25519-dalek.

## 1.3.0

- One command installs everything: the app, an icon on the desktop, the command `rotae` in new terminals, and every
  add-on (FFmpeg, speech to text, background removal, 4x enlargement, PDF passwords, program analysis), each checked.
  `rotae --install-addons` does the last part on its own. Uninstalling takes the add-ons and the PATH entry away again.
- Fixed: the YARA-X add-on downloaded a developers' package for ARM instead of the program.
- Fixed: the speech-to-text add-on could not be downloaded, because whisper.cpp's newest release has no Windows build.
- New app icon: a purple periodic-table tile, "Ro".

## 1.2.1

### Safer
- Undo only moves files a job made to the Recycle Bin; an editor window can only save its edits.
- Quick Look reads only the files it was opened on.
- Help links open only the exact pages they are meant for.
- FFmpeg reads local files only (a crafted playlist can't make it fetch URLs).
- Linux and macOS: Rotae's scratch folder is private to the user instead of a shared one in /tmp.
- Comparing two files in VS Code skips names with quotes (Linux), add-on downloads are capped at 2 GB.

### Fixed
- A recipe with a custom command no longer deletes files that only appeared in the folder meanwhile.
- An unreadable Activity list or findings file is kept as `*.broken.json` instead of being replaced.
- Watched folders never process Rotae's own results again after a long time running.
- CSV: a quote inside a value (`12" pipe`) no longer swallows the rest of the row.
- Redaction covers the last partly covered pixel column and row.
- Quick Look shows details for camera RAW, HEIC and other non-text files instead of garbage text.
- Pasting into a text box in the hub no longer also pastes files.
- An update offer hidden by a job's card comes back when the card goes.
- Failures that happen while the hub is hidden keep the Activity badge lit.
- Vietnamese: the actions search box and a few tooltips that stayed in English are translated.
- A desktop without a tray no longer stops Rotae from starting.

### Accessibility
- Screen readers get the current hub view, the action list as a list box, named icon buttons and
  announced errors.

### For developers
- `npm run check` runs every check; front-end unit and UI tests, ESLint and `cargo fmt --check` in CI.
- `ROTAE_DATA_DIR` runs a separate development copy.

## 1.2.0
- Rotae for Mac (Apple silicon, macOS 14+).

## 1.1.1
- Clearer help when Ubuntu blocks the pentest sandbox; text to PDF fixes on Linux.

## 1.1.0
- Linux version and Pentest user mode.

## 1.0.0
- First release (Windows).
