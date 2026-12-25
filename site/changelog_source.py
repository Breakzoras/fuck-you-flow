# -*- coding: utf-8 -*-
"""What changed in every released version, in both languages.

One entry per release, newest first. Adding a release means adding a dict here
and running build_changelog.py; nothing else knows the history.

Each line is (kind, English, Greek). How a line is written:
- Say what the user notices now, in one or two short sentences.
- Leave out the story behind it: how the fault was found, test counts,
  internal causes, file names, and anything that reads like an apology.
- Fold small fixes into one "Smaller fixes" line.
- The English page is read worldwide. A line that only matters to Greek
  dictation or a Greek keyboard sets its English text to None, so it shows
  on the Greek page alone. build_changelog.py refuses Greek letters or the
  word Greek in any English line.
- House rules for both languages: no em-dash, no emoji, and in Greek no comma
  before the word "και". The Greek speaks to one reader (σου).
"""

# The kinds of line, in the order they appear on the page.
KINDS = {
    "added": ("New", "Νέα"),
    "improved": ("Improved", "Βελτιώσεις"),
    "fixed": ("Fixed", "Διορθώσεις"),
    "known": ("Known issues", "Γνωστά προβλήματα"),
}

RELEASES = [
    {
        "version": "0.9.27",
        "date": "2026-12-25",
        "summary": (
            "A new logo: the name is now written FU FLOW and the raised finger is green.",
            "Νέο λογότυπο: το όνομα γράφεται πια FU FLOW και το σηκωμένο δάχτυλο είναι πράσινο.",
        ),
        "lines": [
            ("improved",
             "The app has a new logo and new lettering. You see it in the app window, the installer, "
             "the taskbar and every icon size. Everything else works as it did in 0.9.26.",
             "Η εφαρμογή έχει νέο λογότυπο και νέα γράμματα στο όνομα. Το βλέπεις στο παράθυρο της εφαρμογής, "
             "στον εγκαταστάτη, στη γραμμή εργασιών και σε κάθε μέγεθος εικονιδίου. Όλα τα υπόλοιπα δουλεύουν όπως "
             "στην 0.9.26."),
        ],
    },
    {
        "version": "0.9.26",
        "date": "2026-12-24",
        "summary": (
            "Bring in your words from other dictation apps, find anything you said with one shortcut and wait less "
            "for the text.",
            "Φέρνεις τις λέξεις σου από άλλες εφαρμογές υπαγόρευσης, βρίσκεις ό,τι είπες με μία συντόμευση και "
            "περιμένεις λιγότερο για το κείμενο.",
        ),
        "lines": [
            ("added",
             "Quick history: press Shift + Alt + H (the left Alt) and your recent dictations open over the window "
             "you work in. Type a word to find one and press Enter to write it there. You can change the shortcut "
             "in Settings.",
             "Γρήγορο ιστορικό: πάτα Shift + Alt + H (το αριστερό Alt) και οι πρόσφατες υπαγορεύσεις σου ανοίγουν "
             "πάνω από το παράθυρο που δουλεύεις. Γράψε μια λέξη για να βρεις αυτή που θέλεις και με Enter γράφεται "
             "εκεί. Τη συντόμευση την αλλάζεις από τις Ρυθμίσεις."),
            ("added",
             "The Dictionary page brings in the words you taught another dictation app, from a CSV, TXT or JSON "
             "file or straight from Wispr Flow on the same computer. You see what would come in before anything is "
             "added, and your own corrections stay as they are.",
             "Το Λεξικό φέρνει τις λέξεις που έμαθες σε άλλη εφαρμογή υπαγόρευσης, από αρχείο CSV, TXT ή JSON ή "
             "κατευθείαν από το Wispr Flow του ίδιου υπολογιστή. Βλέπεις τι θα μπει πριν προστεθεί κάτι και οι "
             "δικές σου διορθώσεις μένουν όπως είναι."),
            ("improved",
             "The text arrives sooner after you stop speaking on a computer that is short of memory, above all with "
             "a large dictionary. The app also takes less memory.",
             "Το κείμενο έρχεται πιο γρήγορα μόλις σταματήσεις να μιλάς σε υπολογιστή που του λείπει μνήμη, ειδικά "
             "με μεγάλο λεξικό. Η εφαρμογή πιάνει και λιγότερη μνήμη."),
            ("improved",
             None,
             "Τα ερωτηματικά μπαίνουν πιο σωστά: πάνε στο κομμάτι που ρωτάει ακόμα κι όταν ακολουθεί κάτι άλλο. "
             "Προτάσεις όπως «Τι θέλω να πω, ...» κρατούν την τελεία τους."),
            ("improved",
             "The installer waits until the old version has closed completely before it replaces it, and changes "
             "nothing if it cannot. It opens in English on a Windows in any language it does not speak.",
             "Ο εγκαταστάτης περιμένει να κλείσει τελείως η παλιά έκδοση πριν την αλλάξει και δεν πειράζει τίποτα "
             "αν δεν μπορεί. Όλα τα μηνύματά του βγαίνουν πια και στα ελληνικά."),
            ("fixed",
             "Fewer words go missing when you pause inside a sentence or say the same phrase twice.",
             "Χάνονται λιγότερες λέξεις όταν κάνεις παύση μέσα στην πρόταση ή λες την ίδια φράση δύο φορές."),
            ("fixed",
             "A sentence the speech engine did not catch is heard a second time, so it can still reach the text.",
             "Μια πρόταση που δεν έπιασε η μηχανή ομιλίας ακούγεται δεύτερη φορά, για να μπει τελικά στο κείμενο."),
            ("fixed",
             "The text reaches the window more reliably while another program, such as Remote Desktop, uses the "
             "clipboard.",
             "Το κείμενο φτάνει πιο σίγουρα στο παράθυρο όταν ένα άλλο πρόγραμμα, όπως η Απομακρυσμένη επιφάνεια "
             "εργασίας, χρησιμοποιεί το πρόχειρο."),
            ("fixed",
             "Shortcuts also work while a window of the app itself is in front.",
             "Οι συντομεύσεις δουλεύουν και όταν είναι μπροστά ένα παράθυρο της ίδιας της εφαρμογής."),
        ],
    },
    {
        "version": "0.9.25",
        "date": "2026-12-14",
        "summary": (
            "Play kept recordings from History, music turns down while you speak and new voice commands send "
            "chat messages and write lists.",
            "Ξανακούς τις ηχογραφήσεις σου από το Ιστορικό, η μουσική χαμηλώνει όσο μιλάς και νέες φωνητικές "
            "εντολές στέλνουν μηνύματα και γράφουν λίστες.",
        ),
        "lines": [
            ("added",
             "History can now play a dictation's recording and show the file in its folder, ready to copy. "
             "It needs \"Also keep the audio\" on in Settings, Privacy, which keeps recordings for 30 days.",
             "Το Ιστορικό παίζει πια την ηχογράφηση μιας υπαγόρευσης και δείχνει το αρχείο στον φάκελο, έτοιμο "
             "για αντιγραφή. Χρειάζεται ανοιχτό το «Κράτα και τον ήχο» στο Απόρρητο των Ρυθμίσεων, που κρατά τις "
             "ηχογραφήσεις 30 μέρες."),
            ("added",
             "Sound from other apps, music and video included, turns down to 15% while you speak and fades back "
             "up when you finish. A switch in Settings turns it off.",
             "Ο ήχος των άλλων εφαρμογών, μαζί η μουσική και τα βίντεο, χαμηλώνει στο 15% όσο μιλάς και "
             "ξανανεβαίνει σιγά σιγά όταν τελειώσεις. Το κλείνεις από τις Ρυθμίσεις."),
            ("added",
             "End a dictation with \"press enter\" and Enter is pressed once the words are in, so a chat message "
             "goes out by voice. A switch in Settings turns it off.",
             "Τελείωσε την υπαγόρευση με «πάτα enter» και το Enter πατιέται μόλις μπουν οι λέξεις, οπότε το "
             "μήνυμα φεύγει με τη φωνή. Το κλείνεις από τις Ρυθμίσεις."),
            ("added",
             "Say \"new message\" between sentences and each part before it is sent as a chat message of its own. "
             "The last part stays in the box for you to check, unless you end with \"new message\" or "
             "\"press enter\".",
             "Πες «νέο μήνυμα» ανάμεσα σε προτάσεις και κάθε κομμάτι πριν από τη φράση στέλνεται ως χωριστό "
             "μήνυμα. Το τελευταίο μένει στο κουτί για να το ελέγξεις, εκτός αν τελειώσεις με «νέο μήνυμα» ή "
             "«πάτα enter»."),
            ("added",
             "Say \"firstly ..., secondly ...\" and a numbered list is written, one item per line. A switch in "
             "Settings turns it off.",
             "Πες «πρώτον ..., δεύτερον ...» και γράφεται αριθμημένη λίστα, ένα στοιχείο σε κάθε γραμμή. Το "
             "κλείνεις από τις Ρυθμίσεις."),
            ("added",
             "A soft sound plays when recording starts and when it stops. A switch in Settings turns it off.",
             "Ένας απαλός ήχος ακούγεται όταν ξεκινά και όταν σταματά η ηχογράφηση. Τον κλείνεις από τις "
             "Ρυθμίσεις."),
            ("improved",
             "The recording is saved to disk while you speak. If the app closes in the middle of a dictation, "
             "Home offers to turn the saved sound into text on the next start.",
             "Η ηχογράφηση σώζεται στον δίσκο όσο μιλάς. Αν η εφαρμογή κλείσει στη μέση μιας υπαγόρευσης, στο "
             "επόμενο άνοιγμα η Αρχική σού προτείνει να γίνει κείμενο ο ήχος που σώθηκε."),
            ("improved",
             "The app remembers the microphones you chose, in order. When your first choice is unplugged it "
             "records from your previous one until it is back, and Home asks about any new microphone you plug in.",
             "Η εφαρμογή θυμάται τα μικρόφωνα που διάλεξες, με τη σειρά. Όταν λείπει το πρώτο, γράφει από το "
             "προηγούμενο ώσπου να ξανασυνδεθεί και για κάθε καινούριο μικρόφωνο σε ρωτάει στην Αρχική."),
            ("improved",
             "If the chosen microphone sends only silence, the recording moves to another real microphone. "
             "A switch in Settings turns it off.",
             "Αν το μικρόφωνο που διάλεξες στέλνει μόνο σιωπή, η ηχογράφηση περνά σε άλλο πραγματικό μικρόφωνο. "
             "Το κλείνεις από τις Ρυθμίσεις."),
            ("improved",
             "When the privacy settings of Windows block the microphone, the app says so and opens the microphone "
             "page of Windows Settings.",
             "Όταν οι ρυθμίσεις απορρήτου των Windows κλείνουν το μικρόφωνο, η εφαρμογή το λέει και ανοίγει τη "
             "σελίδα του μικροφώνου στις Ρυθμίσεις των Windows."),
            ("improved",
             "A short note appears after a dictation whose sound was very noisy, so you know why some words may "
             "be wrong. A switch in Settings turns it off.",
             "Μετά από υπαγόρευση με πολύ θόρυβο βγαίνει ένα μικρό μήνυμα, για να ξέρεις γιατί ίσως βγήκαν λάθος "
             "λέξεις. Το κλείνεις από τις Ρυθμίσεις."),
            ("improved",
             None,
             "Το ελληνικό έτοιμο λεξικό έφτασε τις 767 διορθώσεις."),
            ("fixed",
             "A quiet last sentence at the end of a long dictation is kept in the text.",
             "Μια σιγανή τελευταία πρόταση στο τέλος μεγάλης υπαγόρευσης μένει πια στο κείμενο."),
            ("fixed",
             "Smaller fixes: \"no, no\" said for emphasis stays in the text.",
             "Μικρότερες διορθώσεις: το «όχι, όχι» για έμφαση μένει στο κείμενο, μια εντολή όπως «κάνε αυτό, "
             "πες μου» παίρνει τελεία, μια πρόταση που τελειώνει σε «τα εξής» κρατά την τελεία της και φεύγει η "
             "περιττή απόστροφος μετά από λέξη με λατινικά γράμματα."),
        ],
    },
    {
        "version": "0.9.24",
        "date": "2026-12-04",
        "summary": (
            "A newer speech engine, a start fix for older laptops and more corrections in the ready-made dictionaries.",
            "Νεότερη μηχανή ομιλίας, διόρθωση εκκίνησης για παλιότερα λάπτοπ και περισσότερες διορθώσεις στα έτοιμα λεξικά.",
        ),
        "lines": [
            ("improved",
             "Newer speech engine (whisper.cpp 1.9.6).",
             "Νεότερη μηχανή ομιλίας (whisper.cpp 1.9.6)."),
            ("improved",
             "The ready-made dictionaries have new corrections for words the engine often mishears. "
             "They arrive on their own.",
             "Τα έτοιμα λεξικά έχουν νέες διορθώσεις για λέξεις που η μηχανή ακούει συχνά στραβά. "
             "Έρχονται μόνα τους."),
            ("improved",
             None,
             "Το ελληνικό έτοιμο λεξικό έφτασε τις 742 διορθώσεις."),
            ("fixed",
             "On some older laptops the speech engine closed as soon as it started, even when it wrote with the "
             "processor. It now starts and writes.",
             "Σε κάποια παλιότερα λάπτοπ η μηχανή ομιλίας έκλεινε μόλις ξεκινούσε, ακόμα και όταν έγραφε με τον "
             "επεξεργαστή. Τώρα ξεκινά και γράφει."),
        ],
    },
    {
        "version": "0.9.23",
        "date": "2026-11-26",
        "summary": (
            "A new Disk space meter shows the files the app no longer needs and deletes them with one click.",
            "Ο νέος μετρητής «Χώρος στον δίσκο» δείχνει τα αρχεία που δεν χρειάζεται πια η εφαρμογή και τα σβήνει με ένα κλικ.",
        ),
        "lines": [
            ("added",
             "Next to the card memory there is now a Disk space meter. It shows how much room the app's files take "
             "and what it no longer needs: speech models you do not use, files left by older versions and old safety "
             "copies of the history. One click deletes them. Your dictations, dictionary and recordings stay as they are.",
             "Δίπλα στη μνήμη της κάρτας υπάρχει τώρα ο μετρητής «Χώρος στον δίσκο». Δείχνει πόσο χώρο πιάνουν τα "
             "αρχεία της εφαρμογής και τι δεν χρειάζεται πια: μοντέλα ομιλίας που δεν χρησιμοποιείς, αρχεία από "
             "παλιότερες εκδόσεις και παλιά αντίγραφα ασφαλείας του ιστορικού. Με ένα κλικ σβήνονται. Οι υπαγορεύσεις, "
             "το λεξικό και οι ηχογραφήσεις σου μένουν ως έχουν."),
            ("added",
             "Settings > Privacy has the same Disk space section, with a button that deletes the saved voice recordings.",
             "Στις Ρυθμίσεις > Απόρρητο υπάρχει η ίδια ενότητα «Χώρος στον δίσκο», με κουμπί που σβήνει τις "
             "αποθηκευμένες ηχογραφήσεις."),
            ("improved",
             "When it starts, the app removes old program files and old safety copies on its own. "
             "Speech models go only when you press the button.",
             "Όταν ξεκινά η εφαρμογή σβήνει μόνη της τα παλιά αρχεία προγράμματος και τα παλιά αντίγραφα ασφαλείας. "
             "Τα μοντέλα ομιλίας φεύγουν μόνο όταν πατήσεις το κουμπί."),
            ("improved",
             "Daily safety copies of the history are now kept for seven days. Before, they were kept for fourteen.",
             "Τα ημερήσια αντίγραφα ασφαλείας του ιστορικού κρατιούνται πλέον επτά μέρες. Πριν κρατιούνταν δεκατέσσερις."),
        ],
    },
    {
        "version": "0.9.22",
        "date": "2026-11-22",
        "summary": (
            "When the speech engine cannot start, the app says why in plain words.",
            "Όταν η μηχανή ομιλίας δεν μπορεί να ξεκινήσει η εφαρμογή λέει το γιατί με απλά λόγια και μπαίνουν λιγότερα λάθος ερωτηματικά.",
        ),
        "lines": [
            ("improved",
             "When the speech engine cannot start, the home screen says why and what to do: the processor is too old, "
             "a file or a part of Windows is missing, or the PC needs more free memory. Before, it showed only an error code.",
             "Όταν η μηχανή ομιλίας δεν μπορεί να ξεκινήσει η αρχική οθόνη λέει γιατί και τι να κάνεις: ο επεξεργαστής "
             "είναι πολύ παλιός, λείπει ένα αρχείο ή ένα κομμάτι των Windows ή χρειάζεται περισσότερη ελεύθερη μνήμη. "
             "Πριν έδειχνε μόνο έναν κωδικό σφάλματος."),
            ("improved",
             "A problem report now opens with which part failed and why, so we can help you faster.",
             "Η αναφορά προβλήματος ξεκινά πλέον με το ποιο κομμάτι χάλασε και γιατί, για να σε βοηθήσουμε πιο γρήγορα."),
            ("fixed",
             None,
             "Φράσεις που μοιάζουν με ερώτηση αλλά είναι δήλωση τελειώνουν πλέον με τελεία. Για παράδειγμα "
             "«Πού πάει, δεν ξέρω», «Ξέρεις τι, θα το κάνω αύριο» ή «Γιατί μάλλον θα αργήσω»."),
        ],
    },
    {
        "version": "0.9.21",
        "date": "2026-11-08",
        "summary": (
            "On PCs with two graphics chips, dictation runs on the stronger card.",
            "Σε υπολογιστές με δύο κάρτες γραφικών η υπαγόρευση τρέχει στη δυνατότερη.",
        ),
        "lines": [
            ("fixed",
             "On a laptop or PC with built-in Intel graphics and a separate graphics card, the speech engine "
             "now uses the separate card. Before, it could pick the built-in graphics and write several times slower.",
             "Σε λάπτοπ ή υπολογιστή με ενσωματωμένα γραφικά Intel και ξεχωριστή κάρτα γραφικών η μηχανή ομιλίας "
             "χρησιμοποιεί πλέον την ξεχωριστή κάρτα. Πριν μπορούσε να διαλέξει τα ενσωματωμένα γραφικά και να γράφει "
             "αρκετές φορές πιο αργά."),
        ],
    },
    {
        "version": "0.9.20",
        "date": "2026-11-06",
        "summary": (
            "Dictation works on every Windows PC, also with older graphics or an older processor.",
            "Η υπαγόρευση δουλεύει σε κάθε υπολογιστή με Windows ακόμα και με παλιότερη κάρτα γραφικών ή παλιότερο επεξεργαστή.",
        ),
        "lines": [
            ("fixed",
             "Dictation works on PCs whose graphics have no Vulkan driver, such as older Intel graphics. "
             "There the speech engine writes with the processor.",
             "Η υπαγόρευση δουλεύει σε υπολογιστές που η κάρτα γραφικών τους δεν έχει οδηγό Vulkan, "
             "όπως οι παλιότερες Intel. Εκεί η μηχανή ομιλίας γράφει με τον επεξεργαστή."),
            ("improved",
             "The speech engine picks the fastest code the processor supports and also runs on older processors. "
             "The first dictation after the update can take a few seconds longer while the graphics card gets ready.",
             "Η μηχανή ομιλίας διαλέγει τον πιο γρήγορο κώδικα που υποστηρίζει ο επεξεργαστής σου και τρέχει "
             "και σε παλιότερους. Η πρώτη υπαγόρευση μετά την ενημέρωση μπορεί να αργήσει λίγα δευτερόλεπτα, "
             "όσο ετοιμάζεται η κάρτα γραφικών."),
            ("fixed",
             "The thumbs up tries once more when the connection drops for a moment.",
             "Το μπράβο ξαναδοκιμάζει μία φορά όταν η σύνδεση κοπεί για λίγο."),
        ],
    },
    {
        "version": "0.9.19",
        "date": "2026-11-06",
        "summary": (
            "On Windows the dictation key can press the microphone of the Claude and Codex apps, and hands-free dictation keeps going past 20 minutes.",
            "Στα Windows το πλήκτρο υπαγόρευσης μπορεί να πατά το μικρόφωνο του Claude και του Codex και η υπαγόρευση χωρίς χέρια συνεχίζει και μετά τα 20 λεπτά.",
        ),
        "lines": [
            ("added",
             "Dictate through Claude and Codex (Windows). With the switch on in Settings, the dictation key "
             "presses the microphone of the Claude or Codex desktop app when that window is in front. "
             "That app listens and writes into its own box, and the FU Flow bar shows that you are speaking. "
             "It starts switched off. A short What's new window shows it once after the update.",
             "Υπαγόρευση μέσα από το Claude και το Codex (Windows). Με τον διακόπτη ανοιχτό στις Ρυθμίσεις, "
             "το πλήκτρο υπαγόρευσης πατά το μικρόφωνο της εφαρμογής Claude ή Codex όταν το παράθυρό "
             "της είναι μπροστά. Η ίδια η εφαρμογή ακούει και γράφει στο κουτάκι της και η μπάρα του FU Flow "
             "δείχνει ότι μιλάς. Ξεκινάει κλειστό. Ένα μικρό παράθυρο «Τι νέο υπάρχει» το δείχνει μία φορά μετά την ενημέρωση."),
            ("added",
             "Hands-free dictation keeps going past 20 minutes. Every 20 minutes the text said so far "
             "is written while the microphone keeps recording, so every word is kept, in order.",
             "Η υπαγόρευση χωρίς χέρια συνεχίζει και μετά τα 20 λεπτά. Κάθε 20 λεπτά γράφεται το "
             "κείμενο ως εκεί και το μικρόφωνο συνεχίζει να ηχογραφεί, έτσι κάθε λέξη μένει στη θέση της."),
            ("added",
             "\"Do you like FU Flow?\" in the side menu. One click sends an anonymous thumbs up, with no account. "
             "The site shows how many people gave one, from 25 on.",
             "«Σου αρέσει το FU Flow;» στο πλαϊνό μενού. Ένα κλικ στέλνει ένα ανώνυμο μπράβο, χωρίς λογαριασμό. "
             "Η σελίδα δείχνει πόσοι το έδωσαν, από τα 25 και πάνω."),
            ("improved",
             "The recording badge shows minutes and seconds from 2 minutes on, gives a warning in the "
             "last minute of each part and counts the pieces that are still being written.",
             "Η ένδειξη ηχογράφησης δείχνει λεπτά και δευτερόλεπτα μετά τα 2 λεπτά, προειδοποιεί στο "
             "τελευταίο λεπτό κάθε μέρους και μετράει τα κομμάτια που γράφονται ακόμα."),
            ("improved",
             "Sound file to text shows its progress in percent, has a Stop button and keeps the rest "
             "of the text when one piece cannot be heard.",
             "Το αρχείο ήχου σε κείμενο δείχνει την πρόοδο σε ποσοστό, έχει κουμπί «Σταμάτα» και "
             "κρατά το υπόλοιπο κείμενο όταν ένα κομμάτι δεν ακούγεται καθαρά."),
            ("fixed",
             "Escape stops a dictation at once, also while its text is being written or retried. "
             "Retry brings back every part of a long dictation, in the order it was spoken.",
             "Το Escape σταματά αμέσως την υπαγόρευση, ακόμα και την ώρα που γράφεται ή ξαναδοκιμάζεται. "
             "Η επανάληψη φέρνει πίσω όλα τα μέρη μιας μεγάλης υπαγόρευσης, με τη σειρά που ειπώθηκαν."),
            ("fixed",
             None,
             "Ελληνικά: το «γιατί» με τη σημασία «επειδή» κρατά την τελεία του σε περισσότερες προτάσεις, εκεί που γινόταν ερωτηματικό."),
        ],
    },
    {
        "version": "0.9.17",
        "date": "2026-10-29",
        "summary": (
            "A small fix to the Updates section in Settings.",
            "Μικρή διόρθωση στην ενότητα Ενημερώσεις των Ρυθμίσεων.",
        ),
        "lines": [
            ("fixed",
             "In Settings, the Update now button no longer presses against the line above it. "
             "Rows of buttons that sit one under the other get room to breathe.",
             "Στις Ρυθμίσεις, το κουμπί «Ενημέρωση τώρα» στέκεται πια με άνεση κάτω από τη γραμμή "
             "της έκδοσης. Οι γραμμές με κουμπιά που μπαίνουν η μία κάτω από την άλλη έχουν πλέον "
             "κενό ανάμεσά τους."),
        ],
    },
    {
        "version": "0.9.16",
        "date": "2026-10-29",
        "summary": (
            "A Milestones page with levels and badges, faster paste, and a History that shows "
            "what really reached your text.",
            "Σελίδα Ορόσημα με επίπεδα και σήματα, πιο γρήγορη επικόλληση και Ιστορικό που "
            "δείχνει τι έφτασε πραγματικά στο κείμενό σου.",
        ),
        "lines": [
            ("added",
             "Milestones: your level grows with the words you dictate and the days you use the "
             "app, with titles, 15 badges and a look back over the last 7 days, 30 days or all "
             "time. The button with your level is on the first screen.",
             "Ορόσημα: το επίπεδό σου ανεβαίνει με τις λέξεις που υπαγορεύεις και τις μέρες που "
             "χρησιμοποιείς την εφαρμογή, με τίτλους, 15 σήματα και αναδρομή στις τελευταίες 7 "
             "μέρες, στις 30 ή σε όλο το διάστημα. Το κουμπί με το επίπεδό σου είναι στην αρχική "
             "οθόνη."),
            ("improved",
             "Paste is up to a second faster in programs that read the clipboard on their own, "
             "such as remote desktop and some chat apps.",
             "Η επικόλληση είναι ως ένα δευτερόλεπτο πιο γρήγορη σε προγράμματα που διαβάζουν "
             "μόνα τους το πρόχειρο, όπως η απομακρυσμένη επιφάνεια εργασίας και κάποιες "
             "εφαρμογές συνομιλίας."),
            ("improved",
             "When Ctrl+V reached the right window but another program read the clipboard first, "
             "History now says pasted (likely) and the dictation counts in your statistics. The "
             "text also stays on the clipboard.",
             "Όταν το Ctrl+V έφτασε στο σωστό παράθυρο αλλά άλλο πρόγραμμα διάβασε πρώτο το "
             "πρόχειρο, το Ιστορικό γράφει πλέον «μπήκε (μάλλον)» και η υπαγόρευση μετράει στα "
             "στατιστικά σου. Το κείμενο μένει επίσης στο πρόχειρο."),
            ("improved",
             "Statistics count every dictation that reached you, and keep counting when History "
             "is switched off. Only numbers are kept then, never the text.",
             "Τα στατιστικά μετράνε κάθε υπαγόρευση που σου έφτασε και συνεχίζουν να μετράνε "
             "όταν το Ιστορικό είναι κλειστό. Τότε κρατιούνται μόνο αριθμοί, ποτέ το κείμενο."),
            ("fixed",
             "Chat apps such as Slack, Telegram and Discord get question marks again. Only the "
             "final period follows the app's style.",
             "Οι εφαρμογές συνομιλίας όπως Slack, Telegram και Discord παίρνουν ξανά ερωτηματικό. "
             "Μόνο η τελική τελεία ακολουθεί το ύφος της εφαρμογής."),
            ("fixed",
             None,
             "Το «γιατί» γράφεται «επειδή» όταν λες τη γνώμη σου («γιατί νομίζω ότι...»). Κάθε "
             "πρόταση με ελληνικά γράμματα παίρνει ελληνικό ερωτηματικό."),
            ("fixed",
             "Run cleanup again in History uses the language and the app style of the original dictation.",
             "Το «Ξανακαθάρισμα» στο Ιστορικό χρησιμοποιεί τη γλώσσα και το ύφος εφαρμογής της "
             "αρχικής υπαγόρευσης."),
            ("fixed",
             "A long dictation heard in pieces no longer repeats words where two pieces meet, and "
             "History keeps its language and timing.",
             "Μια μεγάλη υπαγόρευση που ακούστηκε σε κομμάτια δεν επαναλαμβάνει πια λέξεις εκεί "
             "που ενώνονται δύο κομμάτια και το Ιστορικό κρατά τη γλώσσα και τον χρόνο της."),
            ("fixed",
             "Smaller fixes: when one piece fails the rest stop at once and the whole recording is "
             "read again sooner, saving a kept recording no longer delays your next dictation, the "
             "badge for a language mix-up goes away after 30 seconds, and a Windows shutdown is no "
             "longer reported as a crash.",
             "Μικρότερες διορθώσεις: όταν ένα κομμάτι αποτύχει τα υπόλοιπα σταματούν αμέσως και η "
             "ηχογράφηση ξαναδιαβάζεται νωρίτερα, η αποθήκευση ηχογράφησης δεν καθυστερεί πια την "
             "επόμενη υπαγόρευση, η ένδειξη για μπέρδεμα γλωσσών φεύγει μετά από 30 δευτερόλεπτα "
             "και το κλείσιμο των Windows δεν καταγράφεται πια ως σφάλμα."),
            ("known",
             "The update check now also sends the version number you have installed, so we can "
             "count how many copies run each version. No account, name or text goes with it.",
             "Ο έλεγχος ενημερώσεων στέλνει πλέον και τον αριθμό της έκδοσης που έχεις, ώστε να "
             "μετράμε πόσα αντίγραφα τρέχουν κάθε έκδοση. Δεν στέλνει λογαριασμό, όνομα ή κείμενο."),
            ("known",
             "This version is for Windows. Ubuntu Linux stays on 0.9.12 for now.",
             "Η έκδοση αυτή είναι για Windows. Το Ubuntu Linux μένει προς το παρόν στην 0.9.12."),
        ],
    },
    {
        "version": "0.9.15",
        "date": "2026-10-16",
        "summary": (
            "Runs better on computers with a small or older graphics card, ships a newer speech "
            "engine, and keeps the pauses you speak.",
            "Δουλεύει καλύτερα σε υπολογιστές με μικρή ή παλιότερη κάρτα γραφικών, έρχεται με "
            "νεότερη μηχανή ομιλίας και κρατά τις παύσεις σου.",
        ),
        "lines": [
            ("added",
             "Computers with a small graphics card, or none, get a lighter speech model that runs "
             "on the processor and leaves one core free for your other programs. If you already "
             "use a heavier model there, the first screen offers the switch and changes nothing "
             "until you agree.",
             "Οι υπολογιστές με μικρή κάρτα γραφικών, ή χωρίς κάρτα, παίρνουν ένα ελαφρύτερο "
             "μοντέλο ομιλίας που τρέχει στον επεξεργαστή και αφήνει έναν πυρήνα ελεύθερο για τα "
             "άλλα σου προγράμματα. Αν εκεί χρησιμοποιείς ήδη βαρύτερο μοντέλο, η αρχική οθόνη "
             "σου προτείνει την αλλαγή και τίποτα δεν αλλάζει χωρίς το ναι σου."),
            ("added",
             "When the graphics card fails to start, dictation carries on with the processor. On "
             "a computer where speech never started, the app fetches the lighter model by itself "
             "and tells you.",
             "Όταν η κάρτα γραφικών δεν ξεκινά, η υπαγόρευση συνεχίζει με τον επεξεργαστή. Σε "
             "υπολογιστή όπου η ομιλία δεν ξεκίνησε ποτέ, η εφαρμογή κατεβάζει μόνη της το "
             "ελαφρύτερο μοντέλο και σε ενημερώνει."),
            ("added",
             "A line on the first screen tells you when the ready-made dictionary updated itself.",
             "Μια γραμμή στην αρχική οθόνη σε ενημερώνει όταν το έτοιμο λεξικό ενημερώθηκε μόνο του."),
            ("improved",
             "Newer speech engine (whisper.cpp 1.9.5), with fixes for AMD, Intel and NVIDIA cards.",
             "Νεότερη μηχανή ομιλίας (whisper.cpp 1.9.5), με διορθώσεις για κάρτες AMD, Intel και "
             "NVIDIA."),
            ("improved",
             "When the graphics card is busy, long dictations go to the engine in fewer pieces and "
             "the text arrives sooner.",
             "Όταν η κάρτα γραφικών είναι απασχολημένη, οι μεγάλες υπαγορεύσεις πηγαίνουν στη "
             "μηχανή σε λιγότερα κομμάτια και το κείμενο έρχεται νωρίτερα."),
            ("improved",
             "Faster paste in programs that read the clipboard on their own, such as remote "
             "desktop and some chat apps.",
             "Πιο γρήγορη επικόλληση σε προγράμματα που διαβάζουν μόνα τους το πρόχειρο, όπως η "
             "απομακρυσμένη επιφάνεια εργασίας και κάποιες εφαρμογές συνομιλίας."),
            ("improved",
             "Model downloads are steadier: a stalled download stops after a minute and leaves no "
             "half file behind.",
             "Οι λήψεις μοντέλων είναι πιο σταθερές: μια λήψη που κόλλησε σταματά σε ένα λεπτό "
             "και δεν αφήνει μισό αρχείο πίσω."),
            ("improved",
             "If you keep recordings, they are deleted after 30 days. The text in History stays.",
             "Αν κρατάς ηχογραφήσεις, σβήνονται μετά από 30 μέρες. Το κείμενο στο Ιστορικό μένει."),
            ("improved",
             None,
             "Το ελληνικό έτοιμο λεξικό έφτασε τις 373 διορθώσεις. Περισσότερα μηνύματα της "
             "εφαρμογής βγαίνουν πια στα ελληνικά όταν το μενού είναι στα ελληνικά."),
            ("fixed",
             "A pause you speak stays as \"...\" where the engine heard it, and the next word keeps "
             "its small letter.",
             "Μια παύση που κάνεις μένει ως «...» εκεί που την άκουσε η μηχανή και η επόμενη λέξη "
             "κρατά το μικρό της γράμμα."),
            ("fixed",
             "A rising voice adds a question mark only to a short sentence or to one with a "
             "question word.",
             "Η φωνή που ανεβαίνει βάζει ερωτηματικό μόνο σε μικρή πρόταση ή σε πρόταση με λέξη "
             "ερώτησης."),
            ("fixed",
             "Quitting while a dictation is being written waits for it to reach the cursor and "
             "History.",
             "Το κλείσιμο της εφαρμογής την ώρα που γράφεται μια υπαγόρευση περιμένει να φτάσει "
             "στον κέρσορα και στο Ιστορικό."),
            ("fixed",
             "Smaller fixes: a question mark at the end of an English sentence stays, a web "
             "address keeps its small letters at the start of a sentence, History names the "
             "engine of every dictation, and two-core computers use both cores.",
             "Μικρότερες διορθώσεις: το ερωτηματικό στο τέλος αγγλικής πρότασης μένει, μια "
             "διεύθυνση web κρατά τα μικρά της στην αρχή πρότασης, το «κάθετος» πριν από "
             "λατινικά γράμματα γίνεται «/», το Ιστορικό γράφει τη μηχανή κάθε υπαγόρευσης και "
             "οι υπολογιστές με δύο πυρήνες χρησιμοποιούν και τους δύο."),
            ("known",
             "This version is for Windows. Ubuntu Linux stays on 0.9.12 for now.",
             "Αυτή η έκδοση είναι για Windows. Το Ubuntu Linux μένει προς το παρόν στην 0.9.12."),
            ("known",
             "The first dictation after the update can take a few seconds longer while the new "
             "engine prepares your graphics card.",
             "Η πρώτη υπαγόρευση μετά την ενημέρωση μπορεί να αργήσει λίγα δευτερόλεπτα, όσο η "
             "νέα μηχανή προετοιμάζει την κάρτα γραφικών σου."),
        ],
    },
    {
        "version": "0.9.14",
        "date": "2026-10-05",
        "summary": (
            "Ready-made dictionaries for your language, an Edit button for suggestions, and more "
            "accurate punctuation.",
            "Έτοιμα λεξικά για τη γλώσσα σου, κουμπί Διόρθωση στις Προτάσεις και πιο ακριβής στίξη.",
        ),
        "lines": [
            ("added",
             "Ready-made dictionaries. The app can download a hand-checked list of words the "
             "speech engine often mishears in your language. Each list is signed, updates itself "
             "once a day, and any rule you change or delete stays the way you left it. It is "
             "offered on the Home page and under Dictionary, Look for my language.",
             "Έτοιμα λεξικά. Η εφαρμογή κατεβάζει μια λίστα, ελεγμένη με το χέρι, με λέξεις που η "
             "μηχανή ομιλίας ακούει συχνά λάθος στη γλώσσα σου. Το ελληνικό ξεκινά με 248 "
             "διορθώσεις. Κάθε λίστα είναι υπογεγραμμένη, ενημερώνεται μόνη της μία φορά τη μέρα "
             "και ό,τι αλλάξεις ή σβήσεις μένει όπως το άφησες. Θα τη βρεις στην Αρχική και "
             "στο Λεξικό, «Ψάξε για τη γλώσσα μου»."),
            ("added",
             "Dictionary sharing. The corrections in your Dictionary help build the ready-made "
             "dictionaries. What you dictate, your History and your voice stay on your computer. "
             "Sharing is on from the start. Switch it off, or delete what was sent, in Settings, "
             "Privacy.",
             "Μοίρασμα Λεξικού. Οι διορθώσεις του Λεξικού σου βοηθούν να χτιστούν τα έτοιμα "
             "λεξικά. Όσα υπαγορεύεις, το Ιστορικό και η φωνή σου μένουν στον υπολογιστή σου. Το "
             "μοίρασμα είναι ανοιχτό από την αρχή. Το κλείνεις ή σβήνεις όσα στάλθηκαν στις "
             "Ρυθμίσεις, Απόρρητο."),
            ("added",
             "A new install asks which language you speak, so dictation starts in the right "
             "language.",
             "Μια νέα εγκατάσταση ρωτά ποια γλώσσα μιλάς, ώστε η υπαγόρευση να ξεκινά στη σωστή "
             "γλώσσα."),
            ("added",
             "Suggestions have an Edit button. Correct a suggestion that is nearly right, then "
             "accept it.",
             "Οι Προτάσεις έχουν κουμπί Διόρθωση. Φτιάξε μια πρόταση που είναι σχεδόν σωστή και "
             "μετά δέξου την."),
            ("added",
             "A card in the menu invites you to rate the project on GitHub. It goes away once "
             "you press it.",
             "Μια κάρτα στο μενού σε καλεί να ψηφίσεις το project στο GitHub. Φεύγει μόλις την "
             "πατήσεις."),
            ("improved",
             "The names you say most often reach the speech engine first, which helps it "
             "recognize them.",
             "Τα ονόματα που λες πιο συχνά φτάνουν πρώτα στη μηχανή ομιλίας και τα αναγνωρίζει "
             "καλύτερα."),
            ("improved",
             "Edit in History opens the whole transcript at once and grows as you type.",
             "Το Edit στο Ιστορικό ανοίγει ολόκληρο το κείμενο με τη μία και μεγαλώνει όσο γράφεις."),
            ("improved",
             "Punctuation: the word after e.g. or i.e. keeps its small letter, and a domain ending "
             "said on its own, as in \"on .ai\", keeps its space.",
             "Στίξη: η λέξη μετά το «π.χ.» κρατά το μικρό της γράμμα και μια κατάληξη domain που "
             "λες μόνη της, όπως «σε .ai», κρατά το κενό της."),
            ("improved",
             None,
             "Πιο σωστά ερωτηματικά στα ελληνικά. Το «Γιατί» με νόημα «επειδή», οι πλάγιες "
             "ερωτήσεις («δεν ξέρω πού θα πάμε») και το «Τι να σου πω, ...» μένουν δηλώσεις. Μια "
             "φράση που διορθώνει τον εαυτό της κρατά την τελεία της."),
            ("improved",
             None,
             "Πιο καθαρές προτάσεις στα ελληνικά. Μια τελεία εκεί που ενώνονται δύο κομμάτια της "
             "φωνής σου φεύγει, οι μικρές λέξεις μέσα στην πρόταση μένουν με μικρά και μια λέξη "
             "που ειπώθηκε δύο φορές από δισταγμό («από από») γράφεται μία."),
            ("improved",
             "English filler sounds such as \"um\" are left alone in languages where they are "
             "real words.",
             "Οι αγγλικοί ήχοι δισταγμού, όπως το «um», μένουν στη θέση τους σε γλώσσες όπου "
             "είναι κανονικές λέξεις."),
            ("fixed",
             "When a paste is lost, History now shows it as failed.",
             "Όταν μια επικόλληση χάνεται, το Ιστορικό τη δείχνει πια ως αποτυχημένη."),
            ("fixed",
             "Smaller fixes: Suggestions keep ordinary words out of the name list, one name keeps "
             "one spelling, and Delete all data says what stays as it is.",
             "Μικρότερες διορθώσεις: οι Προτάσεις κρατούν τις κοινές λέξεις έξω από τη λίστα "
             "ονομάτων, κάθε όνομα κρατά μία γραφή και η Διαγραφή όλων των δεδομένων λέει τι "
             "μένει όπως είναι."),
            ("known",
             "This version is for Windows. Ubuntu Linux stays on 0.9.12 for now.",
             "Αυτή η έκδοση είναι για Windows. Το Ubuntu Linux μένει προς το παρόν στην 0.9.12."),
        ],
    },
    {
        "version": "0.9.13",
        "date": "2026-09-28",
        "summary": (
            "Send a problem or an idea from inside the app. Also cleaner punctuation, better short "
            "endings, and one paste per dictation in Chromium and Electron apps.",
            "Στείλε πρόβλημα ή ιδέα μέσα από την εφαρμογή. Επίσης πιο καθαρή στίξη, καλύτερα "
            "σύντομα τελειώματα και μία επικόλληση ανά υπαγόρευση σε εφαρμογές Chromium και Electron.",
        ),
        "lines": [
            ("added",
             "Problem or idea? A new line in the menu opens a short form that reaches the maker. "
             "You can add a reply address and the diagnostic log, which you can read before "
             "sending. The log holds app events and errors. Your dictated words are never in it.",
             "Πρόβλημα ή ιδέα; Μια νέα γραμμή στο μενού ανοίγει μια σύντομη φόρμα που φτάνει στον "
             "δημιουργό. Μπορείς να προσθέσεις email για απάντηση και το αρχείο διάγνωσης, που το "
             "διαβάζεις πριν το στείλεις. Το αρχείο έχει συμβάντα και σφάλματα της εφαρμογής. "
             "Όσα υπαγορεύεις δεν μπαίνουν ποτέ."),
            ("added",
             "The menu now shows who makes the app, Luram AI Agency, with a link to its site.",
             "Το μενού δείχνει πια ποιος φτιάχνει την εφαρμογή, τη Luram AI Agency, με σύνδεσμο "
             "στη σελίδα της."),
            ("improved",
             "Short last words after a pause come out right: the engine hears them together with "
             "the words before them.",
             "Τα λίγα τελευταία λόγια μετά από παύση βγαίνουν σωστά: η μηχανή τα ακούει μαζί με "
             "όσα ειπώθηκαν λίγο πριν."),
            ("improved",
             "Cleaner punctuation. A pause inside a sentence stays a pause, a sentence split between "
             "two pieces joins without a stray stop, and a filler word at the start of a sentence "
             "leaves without its comma.",
             "Πιο καθαρή στίξη. Μια παύση μέσα στην πρόταση μένει παύση, μια πρόταση κομμένη σε δύο "
             "κομμάτια ενώνεται χωρίς τελεία στη μέση και μια λέξη γεμίσματος στην αρχή φεύγει μαζί "
             "με το κόμμα της."),
            ("improved",
             None,
             "Το «Γιατί» στην αρχή πρότασης που σημαίνει «επειδή» (Γιατί άμα..., Γιατί σίγουρα..., "
             "Γιατί νομίζω...) δεν παίρνει πια ερωτηματικό."),
            ("improved",
             "A learned rule that rewrites a word you keep as it is elsewhere is switched off.",
             "Ένας μαθημένος κανόνας που αλλάζει λέξη την οποία κρατάς ίδια αλλού σβήνει μόνος του."),
            ("fixed",
             "In Chrome, Claude, Slack and other Chromium or Electron apps, each dictation is pasted "
             "exactly once. If a window does not take it, the text waits on the clipboard.",
             "Σε Chrome, Claude, Slack και άλλες εφαρμογές Chromium ή Electron, κάθε υπαγόρευση "
             "επικολλάται ακριβώς μία φορά. Αν ένα παράθυρο δεν την πάρει, το κείμενο περιμένει "
             "στο πρόχειρο."),
            ("fixed",
             "Smaller fixes: the Home \"today\" row shows today's time saved, the menu fits short "
             "windows, and the memory panel hides on narrow windows.",
             "Μικρότερες διορθώσεις: η γραμμή «σήμερα» της Αρχικής δείχνει τον σημερινό χρόνο που "
             "κέρδισες, το μενού χωράει σε χαμηλά παράθυρα και το πλαίσιο μνήμης κρύβεται σε "
             "στενά παράθυρα."),
            ("known",
             "This version is for Windows. Ubuntu Linux stays on 0.9.12 for now.",
             "Αυτή η έκδοση είναι για Windows. Το Ubuntu Linux μένει προς το παρόν στην 0.9.12."),
        ],
    },
    {
        "version": "0.9.12",
        "date": "2026-09-26",
        "summary": (
            "Now on Ubuntu Linux. Also smarter learning from your edits, Dictionary rules that "
            "know their language, and the speech engine open to your own programs.",
            "Τώρα και σε Ubuntu Linux. Επίσης πιο έξυπνη μάθηση από τις διορθώσεις σου, κανόνες "
            "Λεξικού που ξέρουν τη γλώσσα τους και η μηχανή ομιλίας διαθέσιμη στα δικά σου "
            "προγράμματα.",
        ),
        "lines": [
            ("added",
             "Fuck You Flow runs on Ubuntu Linux 22.04 or newer, as a .deb package or an AppImage, "
             "under X11 and Wayland. It updates itself like the Windows version.",
             "Το Fuck You Flow τρέχει σε Ubuntu Linux 22.04 ή νεότερο, ως πακέτο .deb ή AppImage, "
             "σε X11 και Wayland. Ενημερώνεται μόνο του όπως και στα Windows."),
            ("added",
             "A local endpoint for your own programs, in Settings, Privacy. Scripts and bots on "
             "this computer can send audio and get the text back from the speech engine. It "
             "stays off until you turn it on and answers only programs on this computer.",
             "Τοπική θυρίδα για τα δικά σου προγράμματα, στις Ρυθμίσεις, Απόρρητο. Προγράμματα "
             "και bots σε αυτόν τον υπολογιστή στέλνουν ήχο και παίρνουν πίσω το κείμενο από τη "
             "μηχανή ομιλίας. Μένει κλειστή μέχρι να την ανοίξεις και απαντά μόνο σε "
             "προγράμματα του ίδιου υπολογιστή."),
            ("improved",
             "Learning from your edits now works on long transcripts too. A correction is "
             "learned when you make it twice or when it is a name or a technical term, and a "
             "word you leave as it is elsewhere never becomes a rule. Your earlier edits are "
             "read again once, so new suggestions may be waiting under Suggestions.",
             "Η μάθηση από τις διορθώσεις σου δουλεύει πια και σε μεγάλα κείμενα. Μια διόρθωση "
             "μαθαίνεται όταν την κάνεις δύο φορές ή όταν είναι όνομα ή τεχνικός όρος. Μια λέξη "
             "που αφήνεις ίδια σε άλλα κείμενα δεν γίνεται κανόνας. Οι παλιές σου διορθώσεις "
             "διαβάζονται ξανά μία φορά, οπότε μπορεί να σε περιμένουν νέες Προτάσεις μάθησης."),
            ("improved",
             "Each Dictionary rule belongs to the language of its letters and applies to text in "
             "that language. With two languages chosen, the rules of both work together, English "
             "words inside the other language included. The form picks the language as you type.",
             "Κάθε κανόνας του Λεξικού ανήκει στη γλώσσα των γραμμάτων του και εφαρμόζεται σε "
             "κείμενο αυτής της γλώσσας. Με δύο γλώσσες επιλεγμένες, δουλεύουν μαζί οι κανόνες "
             "και των δύο, μαζί και οι αγγλικές λέξεις μέσα στην άλλη γλώσσα. Η φόρμα διαλέγει "
             "τη γλώσσα όσο γράφεις."),
            ("known",
             "Linux: the AppImage needs a one-time keyboard permission, and the app shows the "
             "command to run. The .deb sets it up during install.",
             "Linux: το AppImage χρειάζεται μία φορά άδεια για το πληκτρολόγιο και η εφαρμογή "
             "δείχνει την εντολή που πρέπει να τρέξεις. Το .deb τη ρυθμίζει μόνο του στην "
             "εγκατάσταση."),
            ("known",
             "Linux under Wayland: per-app styles are skipped, because the app cannot see which "
             "program is in front. Dictation works as usual.",
             "Linux σε Wayland: τα στυλ ανά εφαρμογή δεν εφαρμόζονται, γιατί η εφαρμογή δεν "
             "βλέπει ποιο πρόγραμμα είναι μπροστά. Η υπαγόρευση δουλεύει κανονικά."),
        ],
    },
    {
        "version": "0.9.11",
        "date": "2026-09-25",
        "summary": (
            "A new look called Carbon, and your words stay on the clipboard after pasting into "
            "browsers and the apps built on them.",
            "Νέα εμφάνιση με το όνομα Carbon και οι λέξεις σου μένουν στο πρόχειρο μετά την "
            "επικόλληση σε browsers και στις εφαρμογές που είναι χτισμένες πάνω τους.",
        ),
        "lines": [
            ("added",
             "Carbon, the new default look of the dark theme, with panels that have depth. It "
             "adds no load on the graphics card. The classic flat look is in Settings, General.",
             "Carbon, η νέα προεπιλεγμένη εμφάνιση του σκούρου θέματος, με πάνελ που έχουν "
             "βάθος. Δεν επιβαρύνει την κάρτα γραφικών. Η κλασική επίπεδη εμφάνιση είναι στις "
             "Ρυθμίσεις, Γενικά."),
            ("fixed",
             "In Chrome, Edge and apps built on them, such as Claude and Slack, the words stay on "
             "the clipboard after pasting. If they did not arrive, Ctrl+V brings them back.",
             "Στο Chrome, στον Edge και σε εφαρμογές χτισμένες πάνω τους, όπως το Claude και το "
             "Slack, οι λέξεις μένουν στο πρόχειρο μετά την επικόλληση. Αν δεν έφτασαν, το "
             "Ctrl+V τις φέρνει πίσω."),
        ],
    },
    {
        "version": "0.9.10",
        "date": "2026-09-25",
        "summary": (
            "Pasting that checks the words arrived, a guide that picks the right model, and "
            "steadier results.",
            "Επικόλληση που ελέγχει ότι οι λέξεις έφτασαν, οδηγός που διαλέγει το σωστό "
            "μοντέλο και πιο σταθερά αποτελέσματα.",
        ),
        "lines": [
            ("added",
             "Help me choose: two questions and your graphics card pick the model that suits "
             "you. One click downloads it and switches to it.",
             "Βοήθησέ με να διαλέξω: δύο ερωτήσεις μαζί με την κάρτα γραφικών σου διαλέγουν το "
             "μοντέλο που σου ταιριάζει. Ένα κλικ το κατεβάζει και το ενεργοποιεί."),
            ("added",
             "Every model and engine explains in plain words who it is for and what it asks of "
             "your computer.",
             "Κάθε μοντέλο και κάθε μηχανή εξηγεί με απλά λόγια για ποιον είναι και τι ζητάει "
             "από τον υπολογιστή σου."),
            ("added",
             "The bar warns within six seconds when the microphone sends no sound.",
             "Η μπάρα σε ειδοποιεί μέσα σε έξι δευτερόλεπτα όταν το μικρόφωνο δεν στέλνει ήχο."),
            ("fixed",
             "Pasting checks that the program took the words and tries once more when it did "
             "not. If that fails too, the words wait on the clipboard.",
             "Η επικόλληση ελέγχει ότι το πρόγραμμα πήρε τις λέξεις και ξαναδοκιμάζει όταν δεν "
             "τις πήρε. Αν αποτύχει και πάλι, οι λέξεις περιμένουν στο πρόχειρο."),
            ("fixed",
             "Words could go missing in browsers and Electron apps that moved the focus to their "
             "menu just before the paste.",
             "Οι λέξεις μπορούσαν να χαθούν σε browsers και εφαρμογές Electron που μετέφεραν την "
             "εστίαση στο μενού τους λίγο πριν την επικόλληση."),
            ("fixed",
             "The same recording now gives the same text every time.",
             "Η ίδια ηχογράφηση δίνει πια κάθε φορά το ίδιο κείμενο."),
            ("fixed",
             "Learned corrections match only the exact word you fixed and leave web addresses "
             "alone. An edit that fixes two words teaches both.",
             "Οι μαθημένες διορθώσεις πιάνουν μόνο την ακριβή λέξη που διόρθωσες και αφήνουν "
             "ήσυχες τις διευθύνσεις ιστοσελίδων. Μια διόρθωση σε δύο λέξεις τις μαθαίνει και "
             "τις δύο."),
            ("fixed",
             "Subtitle credits that the engine sometimes added after speech are removed.",
             "Αφαιρούνται οι τίτλοι υποτίτλων που πρόσθετε καμιά φορά η μηχανή μετά την ομιλία."),
            ("fixed",
             None,
             "Το «ό,τι» μένει μία λέξη."),
            ("known",
             "In the Claude desktop app a dictation occasionally does not arrive. The words stay "
             "on the clipboard for Ctrl+V.",
             "Στην εφαρμογή Claude για υπολογιστή, μια υπαγόρευση καμιά φορά δεν φτάνει. Οι "
             "λέξεις μένουν στο πρόχειρο για Ctrl+V."),
        ],
    },
    {
        "version": "0.9.9",
        "date": "2026-09-19",
        "summary": (
            "Better recovery when recognition drifts out of your languages, plus fixes to "
            "startup, shortcuts and pasting.",
            "Καλύτερη ανάκτηση όταν η αναγνώριση ξεφεύγει από τις γλώσσες σου και διορθώσεις "
            "στην εκκίνηση, στις συντομεύσεις και στην επικόλληση.",
        ),
        "lines": [
            ("fixed",
             "When recognition returns a language you did not choose, the recording is kept so "
             "you can try again. The same goes for imported audio.",
             "Όταν η αναγνώριση βγάζει γλώσσα που δεν διάλεξες, η ηχογράφηση κρατιέται για νέα "
             "προσπάθεια. Το ίδιο ισχύει και για τα αρχεία ήχου που εισάγεις."),
            ("fixed",
             "Startup shows a retry button when the settings take too long to load.",
             "Η εκκίνηση δείχνει κουμπί επανάληψης όταν οι ρυθμίσεις αργούν να φορτώσουν."),
            ("fixed",
             "A new cloud provider address or model takes effect at once.",
             "Μια νέα διεύθυνση ή νέο μοντέλο του παρόχου στο διαδίκτυο ισχύει αμέσως."),
            ("improved",
             "Imported recordings are always left out of the saved-audio cleanup.",
             "Τα αρχεία ήχου που εισάγεις μένουν πάντα έξω από τον καθαρισμό των αποθηκευμένων "
             "ηχογραφήσεων."),
            ("fixed",
             "Smaller fixes: the stop key, dragging the bar, shortcut fields, dollar signs in "
             "snippets, sentence punctuation, the newest log in Diagnostics and the screen reader "
             "language.",
             "Μικρότερες διορθώσεις: το πλήκτρο διακοπής, το σύρσιμο της μπάρας, τα πεδία "
             "συντομεύσεων, το σύμβολο του δολαρίου στα αποσπάσματα, η στίξη στις προτάσεις, το "
             "νεότερο αρχείο στα Διαγνωστικά και η γλώσσα των αναγνωστών οθόνης."),
            ("known",
             "A blank white window sometimes appears above the listening indicator.",
             "Ένα λευκό παράθυρο εμφανίζεται μερικές φορές πάνω από την ένδειξη ακρόασης."),
            ("known",
             "Text in a third language written in Latin letters can still slip through.",
             "Κείμενο τρίτης γλώσσας με λατινικά γράμματα μπορεί ακόμα να περάσει."),
        ],
    },
    {
        "version": "0.9.8",
        "date": "2026-09-17",
        "summary": (
            "The language lock now checks every part of a dictation.",
            "Το κλείδωμα γλώσσας ελέγχει πια κάθε κομμάτι της υπαγόρευσης.",
        ),
        "lines": [
            ("fixed",
             "The language lock from 0.9.7 now works. Each part of a dictation is checked and "
             "heard again in your language when it strays, and one word in another alphabet is "
             "enough to catch it.",
             "Το κλείδωμα γλώσσας της 0.9.7 δουλεύει πια. Κάθε κομμάτι της υπαγόρευσης ελέγχεται "
             "και ακούγεται ξανά στη γλώσσα σου όταν ξεφύγει. Αρκεί και μία λέξη σε άλλο "
             "αλφάβητο για να το πιάσει."),
            ("known",
             "When the last part of a dictation has to be heard again, the text arrives up to a "
             "second and a half later.",
             "Όταν το τελευταίο κομμάτι μιας υπαγόρευσης χρειάζεται δεύτερο άκουσμα, το κείμενο "
             "φτάνει ως ενάμισι δευτερόλεπτο αργότερα."),
            ("known",
             "A single English word said on its own can come out in the letters of your language.",
             "Μια αγγλική λέξη ειπωμένη μόνη της μπορεί να βγει με τα γράμματα της γλώσσας σου."),
        ],
    },
    {
        "version": "0.9.7",
        "date": "2026-09-16",
        "summary": (
            "Your dictation language stays yours, thirty-three languages to choose from, a bar "
            "you can place anywhere, and a crash fix.",
            "Η γλώσσα της υπαγόρευσης μένει η δική σου, τριάντα τρεις γλώσσες για να διαλέξεις, "
            "μπάρα που μπαίνει όπου θέλεις και μια διόρθωση κατάρρευσης.",
        ),
        "lines": [
            ("added",
             "Choose your language in Settings, Language, from thirty-three. The modes are your "
             "language with English, your language only, English only, or auto-detect. A new "
             "install starts with the language of Windows.",
             "Διαλέγεις τη γλώσσα σου στις Ρυθμίσεις, Γλώσσα, ανάμεσα σε τριάντα τρεις. Οι "
             "λειτουργίες είναι η γλώσσα σου με αγγλικά, μόνο η γλώσσα σου, μόνο αγγλικά ή "
             "αυτόματη ανίχνευση. Μια νέα εγκατάσταση ξεκινά με τη γλώσσα των Windows."),
            ("added",
             "Drag the bar to any edge of the screen and it stays there. Settings, Overlay can "
             "show it, so you can move it without dictating.",
             "Σέρνεις τη μπάρα σε όποια άκρη της οθόνης θέλεις και μένει εκεί. Οι Ρυθμίσεις, "
             "Μπάρα τη δείχνουν, για να τη μετακινήσεις χωρίς να υπαγορεύεις."),
            ("improved",
             "The discreet style is a single dot: red while listening, green when done, amber "
             "when the words wait on the clipboard.",
             "Η διακριτική εμφάνιση είναι μία τελεία: κόκκινη όσο ακούει, πράσινη όταν τελειώσει, "
             "πορτοκαλί όταν οι λέξεις περιμένουν στο πρόχειρο."),
            ("fixed",
             "In the mixed mode a short phrase could come out in an unrelated language. Anything "
             "outside your two languages is now heard again in yours.",
             "Στη μεικτή λειτουργία μια σύντομη φράση μπορούσε να βγει σε άσχετη γλώσσα. Ό,τι "
             "βγαίνει έξω από τις δύο γλώσσες σου ακούγεται πια ξανά στη δική σου."),
            ("fixed",
             "The app could close during the first hour after Windows started.",
             "Η εφαρμογή μπορούσε να κλείσει την πρώτη ώρα μετά την εκκίνηση των Windows."),
            ("fixed",
             "The Windows clipboard history (Win+V) could leave a paste empty.",
             "Το ιστορικό προχείρου των Windows (Win+V) μπορούσε να αφήσει άδεια μια επικόλληση."),
        ],
    },
    {
        "version": "0.9.6",
        "date": "2026-09-11",
        "summary": (
            "Updates that announce themselves, a faster paste, mouse button shortcuts, a steadier "
            "hotkey and many fixes. It includes the unreleased 0.9.4 and 0.9.5.",
            "Ενημερώσεις που ανακοινώνονται μόνες τους, πιο γρήγορη επικόλληση, συντομεύσεις στα "
            "κουμπιά του ποντικιού, πιο σταθερό πλήκτρο και πολλές διορθώσεις. Περιλαμβάνει και "
            "τις 0.9.4 και 0.9.5, που δεν δημοσιεύτηκαν.",
        ),
        "lines": [
            ("added",
             "The app checks for a new version shortly after it opens and shows an Update now "
             "card, waiting until you finish if you are dictating. Check for updates is also in "
             "the tray menu.",
             "Η εφαρμογή ψάχνει νέα έκδοση λίγο αφού ανοίξει και δείχνει μια κάρτα Ενημέρωση "
             "τώρα. Αν υπαγορεύεις εκείνη τη στιγμή, περιμένει να τελειώσεις. Ο Έλεγχος για "
             "ενημερώσεις υπάρχει και στο μενού του εικονιδίου."),
            ("added",
             "The side buttons of a mouse (Mouse4, Mouse5) can be shortcuts, alone or with Ctrl, "
             "Shift and Alt.",
             "Τα πλαϊνά κουμπιά του ποντικιού (Mouse4, Mouse5) γίνονται συντομεύσεις, μόνα τους "
             "ή με Ctrl, Shift και Alt."),
            ("added",
             "Diagnostics has a Key check that shows live what your hotkey sends.",
             "Τα Διαγνωστικά έχουν Έλεγχο πλήκτρου που δείχνει ζωντανά τι στέλνει το πλήκτρο σου."),
            ("improved",
             "Pasting is faster and more reliable: the words are on the clipboard before the key "
             "press.",
             "Η επικόλληση είναι πιο γρήγορη και πιο αξιόπιστη: οι λέξεις μπαίνουν στο πρόχειρο "
             "πριν πατηθεί το πλήκτρο."),
            ("improved",
             "Dictated words stay in the Windows clipboard history (Win+V) and are kept out of "
             "the cloud clipboard.",
             "Οι λέξεις που υπαγορεύεις μένουν στο ιστορικό προχείρου των Windows (Win+V) και "
             "μένουν έξω από το πρόχειρο του σύννεφου."),
            ("improved",
             "The hotkey recovers within a second when a busy Windows drops it.",
             "Το πλήκτρο επανέρχεται μέσα σε ένα δευτερόλεπτο όταν ένα φορτωμένο σύστημα το χάσει."),
            ("improved",
             "The program, its folders and its files carry the product name. Your settings, "
             "history and models move over by themselves.",
             "Το πρόγραμμα, οι φάκελοί του και τα αρχεία του έχουν το όνομα του προϊόντος. Οι "
             "ρυθμίσεις, το ιστορικό και τα μοντέλα σου μεταφέρονται μόνα τους."),
            ("fixed",
             "On keyboards where the right Alt types accented letters and symbols, typing them "
             "no longer starts a dictation.",
             "Σε πληκτρολόγια όπου το δεξί Alt γράφει τονισμένα γράμματα και σύμβολα, η "
             "πληκτρολόγησή τους δεν ξεκινά πια υπαγόρευση."),
            ("fixed",
             None,
             "Η καταγραφή συντόμευσης με το δεξί Alt σε ελληνικό πληκτρολόγιο αποθηκεύεται πια "
             "σωστά."),
            ("fixed",
             "Deleting a History entry that came from an audio file keeps your original file.",
             "Η διαγραφή μιας εγγραφής του Ιστορικού που ήρθε από αρχείο ήχου κρατάει το αρχικό "
             "σου αρχείο."),
            ("fixed",
             "Pictures, files and formatted text on the clipboard come through a dictation "
             "unchanged.",
             "Εικόνες, αρχεία και μορφοποιημένο κείμενο στο πρόχειρο μένουν άθικτα μετά από "
             "υπαγόρευση."),
            ("fixed",
             "If the last part of a long dictation fails, the rest is kept.",
             "Αν αποτύχει το τελευταίο κομμάτι μιας μεγάλης υπαγόρευσης, κρατιέται το υπόλοιπο."),
            ("fixed",
             "Installing over an older version closes the old one first, and your settings "
             "survive a file that cannot be read for a moment. Delete all data also removes the "
             "backups.",
             "Η εγκατάσταση πάνω σε παλαιότερη έκδοση κλείνει πρώτα την παλιά και οι ρυθμίσεις "
             "σου αντέχουν ένα αρχείο που δεν διαβάζεται για μια στιγμή. Η Διαγραφή όλων των "
             "δεδομένων σβήνει και τα αντίγραφα ασφαλείας."),
            ("fixed",
             "Smaller fixes in History (corrections, Paste, Copy), in Settings (shortcuts, the "
             "Save button, the startup switch, retention) and in the note window, which now "
             "follows your language and wraps its text.",
             "Μικρότερες διορθώσεις στο Ιστορικό (διορθώσεις, Επικόλληση, Αντιγραφή), στις "
             "Ρυθμίσεις (συντομεύσεις, κουμπί Αποθήκευση, διακόπτης εκκίνησης, διατήρηση) και στο "
             "μικρό παράθυρο, που ακολουθεί πια τη γλώσσα σου και αναδιπλώνει το κείμενο."),
        ],
    },
    {
        "version": "0.9.3",
        "date": "2026-09-08",
        "summary": (
            "Two small fixes to updating.",
            "Δύο μικρές διορθώσεις στην ενημέρωση.",
        ),
        "lines": [
            ("fixed",
             "The new version bar repeated a word.",
             "Η μπάρα νέας έκδοσης επαναλάμβανε μια λέξη."),
            ("fixed",
             "An automatic check could interrupt an update that was already downloading.",
             "Ένας αυτόματος έλεγχος μπορούσε να διακόψει μια ενημέρωση που κατέβαινε ήδη."),
        ],
    },
    {
        "version": "0.9.2",
        "date": "2026-09-08",
        "summary": (
            "Updates from inside the app, recordings turned into text, and a window that keeps "
            "your words when a paste cannot land.",
            "Ενημερώσεις μέσα από την εφαρμογή, ηχογραφήσεις που γίνονται κείμενο και ένα "
            "παράθυρο που κρατάει τις λέξεις σου όταν μια επικόλληση δεν βρίσκει στόχο.",
        ),
        "lines": [
            ("added",
             "The app checks for a newer version at each start. Nothing downloads until you "
             "press the button.",
             "Η εφαρμογή ελέγχει για νεότερη έκδοση σε κάθε άνοιγμα. Δεν κατεβαίνει τίποτα μέχρι "
             "να πατήσεις το κουμπί."),
            ("added",
             "Turn a recording you already have into text: Home, Sound file to text, up to 90 "
             "minutes.",
             "Μια ηχογράφηση που έχεις ήδη γίνεται κείμενο: Αρχική, Αρχείο ήχου σε κείμενο, έως "
             "90 λεπτά."),
            ("added",
             "When a dictation cannot reach the program you were in, a small window shows the "
             "words. You can switch it off in Settings, Insertion.",
             "Όταν μια υπαγόρευση δεν φτάνει στο πρόγραμμα που ήσουν, ένα μικρό παράθυρο δείχνει "
             "τις λέξεις. Το κλείνεις από τις Ρυθμίσεις, Εισαγωγή κειμένου."),
            ("added",
             "A graphics card left switched off is turned on when it can be used.",
             "Μια κάρτα γραφικών που είχε μείνει κλειστή ανοίγει όταν μπορεί να χρησιμοποιηθεί."),
            ("improved",
             "Speech models move to your data folder on the first run, which keeps updates near "
             "70 MB. They stay when you uninstall.",
             "Τα μοντέλα ομιλίας μεταφέρονται στον φάκελο δεδομένων σου στο πρώτο άνοιγμα, οπότε "
             "οι ενημερώσεις μένουν γύρω στα 70 MB. Μένουν εκεί και αν απεγκαταστήσεις."),
            ("improved",
             "Crashes are written to the logs, so they can be looked into.",
             "Οι καταρρεύσεις γράφονται στα αρχεία καταγραφής, ώστε να μπορούν να ερευνηθούν."),
            ("fixed",
             "A rare crash while reading the clipboard.",
             "Ένα σπάνιο κλείσιμο της εφαρμογής την ώρα που διάβαζε το πρόχειρο."),
            ("fixed",
             "Smaller fixes: the note window's buttons and theme, the Windows startup entry, and "
             "the Settings page keeping what you type.",
             "Μικρότερες διορθώσεις: τα κουμπιά και το θέμα του μικρού παραθύρου, η αυτόματη "
             "εκκίνηση των Windows και η σελίδα Ρυθμίσεις, που κρατάει ό,τι γράφεις."),
        ],
    },
    {
        "version": "0.9.1",
        "date": "2026-09-06",
        "summary": (
            "Clear reporting when a paste goes nowhere, and an interface that follows your "
            "language everywhere.",
            "Καθαρή ενημέρωση όταν μια επικόλληση δεν πάει πουθενά και περιβάλλον που ακολουθεί "
            "τη γλώσσα σου παντού.",
        ),
        "lines": [
            ("fixed",
             "A dictation aimed at the desktop or the taskbar is reported: the text stays on the "
             "clipboard and the app says which window was in front.",
             "Μια υπαγόρευση προς την επιφάνεια εργασίας ή τη γραμμή εργασιών αναφέρεται: το "
             "κείμενο μένει στο πρόχειρο και η εφαρμογή λέει ποιο παράθυρο ήταν μπροστά."),
            ("fixed",
             "Model descriptions follow the interface language.",
             "Οι περιγραφές των μοντέλων ακολουθούν τη γλώσσα της εφαρμογής."),
            ("added",
             "A new install picks up the language of Windows. Both the interface and the "
             "dictation language can be changed in Settings, Language.",
             "Μια νέα εγκατάσταση παίρνει τη γλώσσα των Windows. Η γλώσσα της εφαρμογής και η "
             "γλώσσα υπαγόρευσης αλλάζουν από τις Ρυθμίσεις, Γλώσσα."),
            ("added",
             "Settings, Speech models shows which device the engine runs on.",
             "Οι Ρυθμίσεις, Μοντέλα ομιλίας δείχνουν σε ποια συσκευή τρέχει η μηχανή."),
            ("added",
             "An event log keeps seven days of what happened and what failed. It never holds "
             "the text you dictate.",
             "Ένα ημερολόγιο συμβάντων κρατάει επτά μέρες από ό,τι έγινε και ό,τι απέτυχε. Το "
             "κείμενο που υπαγορεύεις δεν μπαίνει ποτέ μέσα."),
        ],
    },
    {
        "version": "0.9.0",
        "date": "2026-09-06",
        "summary": (
            "The first public release: one key, two languages in one sentence, everything on "
            "your own computer.",
            "Η πρώτη δημόσια έκδοση: ένα πλήκτρο, δύο γλώσσες στην ίδια πρόταση και τα πάντα "
            "στον δικό σου υπολογιστή.",
        ),
        "lines": [
            ("added",
             "Hold the right Alt, speak, press it again. The text appears where your cursor is, "
             "in any program, and two languages can share one sentence.",
             "Κρατάς το δεξί Alt, μιλάς, το πατάς ξανά. Το κείμενο εμφανίζεται εκεί που είναι ο "
             "κέρσορας, σε οποιοδήποτε πρόγραμμα. Δύο γλώσσες χωράνε στην ίδια πρόταση."),
            ("added",
             "The installer includes everything, with graphics acceleration on AMD, Intel and "
             "NVIDIA cards. Nothing downloads later.",
             "Ο installer τα έχει όλα μέσα, με επιτάχυνση σε κάρτες γραφικών AMD, Intel και "
             "NVIDIA. Τίποτα δεν κατεβαίνει αργότερα."),
            ("added",
             "The first start looks at your computer and picks the model and settings that fit.",
             "Το πρώτο άνοιγμα εξετάζει τον υπολογιστή σου και διαλέγει το μοντέλο και τις "
             "ρυθμίσεις που ταιριάζουν."),
        ],
    },
]
