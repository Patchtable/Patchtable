"""Erzeugt crates/pt-app/src/achievements_defs.rs und ergänzt die englischen Texte in assets/i18n/en.json.
Aufruf: python3 tools/gen-achievements.py   (Regeln stehen in crates/pt-app/src/achievements.rs)"""
import os
ROOT=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# (id, category, de name, de description, en name, en description, secret)
A = []
def a(i, cat, dn, dd, en, ed, secret=False): A.append((i, cat, dn, dd, en, ed, secret))

C1="Tisch"; C2="Rhythmus"; C3="Harmonie und Tempo"; C4="Klang und Modulation"; C5="Szenen und Song"
C6="Bedienung"; C7="Ausdauer"; C8="Lernen"; C9="Online"; C10="Sonstiges"; C11="Geheim"

# --- Table
a("first_puck",C1,"Erster Puck","Du hast deinen ersten Puck auf den Tisch gelegt.","First puck","You placed your first puck on the table.")
a("five_pucks",C1,"Voller Tisch","Fünf Pucks liegen auf dem Tisch.","Full table","Five pucks are on the table.")
a("ten_pucks",C1,"Dichtes Gedränge","Zehn Pucks liegen gleichzeitig auf dem Tisch.","Crowded","Ten pucks on the table at once.")
a("twenty_pucks",C1,"Großer Saal","Zwanzig Pucks auf einem Tisch.","Big hall","Twenty pucks on one table.")
a("thirty_pucks",C1,"Wall of Sound","Dreißig Pucks auf einem Tisch.","Wall of sound","Thirty pucks on one table.")
a("types_5",C1,"Abwechslung","Fünf verschiedene Puck-Typen benutzt.","Variety","Used five different puck types.")
a("types_10",C1,"Vielfalt","Zehn verschiedene Puck-Typen benutzt.","Diversity","Used ten different puck types.")
a("types_20",C1,"Klangforscher","Zwanzig verschiedene Puck-Typen benutzt.","Sound explorer","Used twenty different puck types.")
a("types_30",C1,"Enzyklopädist","Dreißig verschiedene Puck-Typen benutzt.","Encyclopedist","Used thirty different puck types.")
a("all_sources",C1,"Alle Quellen","Jede Klangquelle (außer Plugins) mindestens einmal benutzt.","Every source","Used every sound source (except plugins) at least once.")
a("all_fx",C1,"Alle Effekte","Jeden Effekt mindestens einmal benutzt.","Every effect","Used every effect at least once.")
a("all_mods",C1,"Alle Modulatoren","Jeden Modulator mindestens einmal benutzt.","Every modulator","Used every modulator at least once.")
a("drumkit",C1,"Schlagzeuger","Kick, Snare und Hi-Hat liegen zusammen auf dem Tisch.","Drummer","Kick, snare and hi-hat on the table together.")
a("full_band",C1,"Ganze Band","Schlagzeug, Bass und eine Melodie- oder Flächenstimme spielen zusammen.","Full band","Drums, bass and a melody or pad voice on one table.")
a("mute_puck",C1,"Pssst","Du hast einen Puck stummgeschaltet.","Shhh","You muted a puck.")
a("bypass_puck",C1,"Umgangen","Du hast einen Effekt umgangen (Bypass).","Bypassed","You bypassed an effect.")
a("vst_puck",C1,"Plugin-Fan","Ein VST3-Plugin liegt als Puck auf dem Tisch.","Plugin fan","A VST3 plugin sits on the table as a puck.")
a("own_sample",C1,"Eigener Klang","Ein Puck spielt dein eigenes Sample.","Your own sound","A puck plays your own sample.")
# --- Rhythmus
a("first_steps",C2,"Erster Takt","Du hast Schritte im Step-Ring gesetzt.","First bar","You set steps in the step ring.")
a("pattern_dense",C2,"Vollgas","Ein Muster mit mindestens zwölf gesetzten Schritten.","Full throttle","A pattern with at least twelve steps set.")
a("four_floor",C2,"Vier auf den Boden","Eine Kick auf jedem Viertel: Schritte 1, 5, 9 und 13.","Four on the floor","A kick on every beat: steps 1, 5, 9 and 13.")
a("accent",C2,"Betont","Du hast einen Akzent gesetzt.","Accented","You set an accent.")
a("slide",C2,"Gleiter","Du hast einen Slide gesetzt.","Glider","You set a slide.")
a("prob",C2,"Würfelglück","Ein Schritt spielt nur mit einer Wahrscheinlichkeit unter 100 %.","Roll of the dice","A step plays with a probability below 100 %.")
a("ratchet",C2,"Ratsche","Ein Schritt wird mehrfach wiederholt.","Ratchet","A step repeats several times.")
a("microtiming",C2,"Mikro-Timing","Du hast einen Schritt leicht verschoben.","Micro-timing","You nudged a step slightly off the grid.")
a("swing",C2,"Swing","Ein Muster oder der Tisch swingt.","Swing","A pattern or the whole table swings.")
a("hold",C2,"Gehalten","Ein Schritt klingt länger als einen Schritt.","Held","A step sounds longer than one step.")
a("odd_len",C2,"Krumme Takte","Ein Muster mit ungerader Länge (zum Beispiel 5, 7 oder 12).","Odd meter","A pattern with an unusual length (for example 5, 7 or 12).")
a("long_pat",C2,"Langer Atem","Ein Muster mit mindestens 32 Schritten.","Long breath","A pattern with at least 32 steps.")
a("short_pat",C2,"Kurz und knackig","Ein Muster mit höchstens 4 Schritten.","Short and sweet","A pattern with at most 4 steps.")
a("polyrhythm",C2,"Polyrhythmik","Zwei Muster mit unterschiedlicher Länge laufen gegeneinander.","Polyrhythm","Two patterns with different lengths run against each other.")
a("custom_notes",C2,"Eigene Töne","Du hast Töne für einzelne Schritte geändert.","Your own notes","You changed the notes of individual steps.")
a("groove",C2,"Groove-Gefühl","Du hast einen Groove gewählt.","Groove feeling","You picked a groove.")
# --- Harmony and tempo
a("key_set",C3,"Tonart gewählt","Du hast Grundton oder Tonleiter geändert.","Key chosen","You changed the key or scale.")
a("chord_prog",C3,"Akkordfolge","Eine Akkordfolge begleitet deinen Tisch.","Chord progression","A chord progression accompanies your table.")
a("custom_prog",C3,"Eigene Folge","Du hast eine eigene Akkordfolge gebaut.","Your own progression","You built your own chord progression.")
a("scales_3",C3,"Skalen-Entdecker","Drei verschiedene Tonleitern ausprobiert.","Scale explorer","Tried three different scales.")
a("scales_6",C3,"Skalen-Meister","Sechs verschiedene Tonleitern ausprobiert.","Scale master","Tried six different scales.")
a("keys_all",C3,"Zwölf Töne","Alle zwölf Grundtöne benutzt.","Twelve notes","Used all twelve root notes.")
a("bpm_fast",C3,"Schnell","Tempo ab 160 BPM.","Fast","Tempo of 160 BPM or more.")
a("bpm_max",C3,"Am Anschlag","Tempo ab 178 BPM.","Flat out","Tempo of 178 BPM or more.")
a("bpm_slow",C3,"Gemütlich","Tempo bis 80 BPM.","Easygoing","Tempo of 80 BPM or less.")
a("bpm_min",C3,"Zeitlupe","Tempo bis 72 BPM.","Slow motion","Tempo of 72 BPM or less.")
# --- Sound and modulation
a("first_mod",C4,"Bewegung im Klang","Ein Modulator (zum Beispiel LFO) liegt auf dem Tisch.","Movement in sound","A modulator (for example an LFO) is on the table.")
a("mods_3",C4,"Modulations-Fan","Drei Modulatoren auf einem Tisch.","Modulation fan","Three modulators on one table.")
a("sidechain",C4,"Pumpen","Du hast einen Sidechain eingerichtet.","Pumping","You set up a sidechain.")
a("duck",C4,"Ducking","Du hast ein Ducking eingerichtet.","Ducking","You set up ducking.")
a("custom_env",C4,"Eigene Hüllkurve","Du hast eine Hüllkurve verändert.","Your own envelope","You changed an envelope.")
a("fx_chain",C4,"Effektkette","Drei Effekte liegen gleichzeitig auf dem Tisch.","Effect chain","Three effects on the table at once.")
a("bus_used",C4,"Gruppenarbeit","Ein Bus fasst mehrere Pucks zusammen.","Group work","A bus groups several pucks.")
a("first_motion",C4,"Bewegung","Du hast eine Bewegung aufgenommen.","Motion","You recorded a motion.")
a("motion_3",C4,"Choreografie","Drei Bewegungen laufen gleichzeitig.","Choreography","Three motions run at the same time.")
a("first_cable",C4,"Verkabelt","Du hast ein eigenes Kabel gelegt.","Wired up","You made a cable of your own.")
a("cables_5",C4,"Kabelsalat","Fünf eigene Kabel auf einem Tisch.","Cable spaghetti","Five cables of your own on one table.")
a("multi_cable",C4,"Mehrfachkabel","Ein Puck führt zu mehreren Zielen.","Multi-cable","One puck feeds several targets.")
a("manual_mode",C4,"Handverkabelt","Du hast auf manuelle Verkabelung umgestellt.","Hand-wired","You switched to manual cabling.")
# --- Scenes and song
a("first_scene",C5,"Szenen-Wechsler","Du hast eine Szene gespeichert.","Scene switcher","You stored a scene.")
a("scenes_4",C5,"Vierer-Bank","Vier Szenen gespeichert.","Bank of four","Four scenes stored.")
a("scenes_8",C5,"Alle acht","Alle acht Szenen-Plätze belegt.","All eight","All eight scene slots in use.")
a("song_built",C5,"Arrangeur","Ein Song aus mindestens zwei Abschnitten.","Arranger","A song with at least two sections.")
a("song_play",C5,"Songwriter","Du hast einen Song abgespielt.","Songwriter","You played a song.")
a("scene_switch_10",C5,"Live-Wechsler","Zehnmal zwischen Szenen gewechselt.","Live switcher","Switched between scenes ten times.")
# --- Bedienung
a("play_first",C6,"Und los!","Du hast zum ersten Mal Play gedrückt.","Here we go","You pressed play for the first time.")
a("play_25",C6,"Taktgeber","Fünfundzwanzigmal Play gedrückt.","Timekeeper","Pressed play twenty-five times.")
a("undo_first",C6,"Zurück!","Du hast etwas rückgängig gemacht.","Take it back","You undid something.")
a("undo_25",C6,"Perfektionist","Fünfundzwanzigmal rückgängig gemacht.","Perfectionist","Undid something twenty-five times.")
a("redo_first",C6,"Doch nicht","Du hast etwas wiederhergestellt.","On second thought","You redid something.")
a("duplicate_first",C6,"Doppelgänger","Du hast einen Puck dupliziert.","Doppelgänger","You duplicated a puck.")
a("clone_army",C6,"Klon-Armee","Zehnmal dupliziert.","Clone army","Duplicated ten times.")
a("copy_paste",C6,"Kopieren und Einfügen","Du hast Pucks eingefügt.","Copy and paste","You pasted pucks.")
a("delete_first",C6,"Aufräumen","Du hast einen Puck gelöscht.","Tidying up","You deleted a puck.")
a("delete_25",C6,"Großreinemachen","Fünfundzwanzigmal gelöscht.","Spring cleaning","Deleted something twenty-five times.")
a("zoom",C6,"Nahaufnahme","Du hast den Tisch gezoomt.","Close-up","You zoomed the table.")
a("fit",C6,"Überblick","Du hast den Tisch ins Bild gerückt.","Overview","You fit the table into view.")
a("tap_tempo",C6,"Tipp-Tempo","Du hast das Tempo vier Mal angetippt.","Tap tempo","You tapped the tempo four times.")
a("inspector",C6,"Genau hingeschaut","Du hast einen Puck im Inspector geöffnet.","A closer look","You opened a puck in the inspector.")
a("stage",C6,"Bühne frei","Du hast die Bühnen-Ansicht benutzt.","Take the stage","You used the stage view.")
a("commands",C6,"Kommandozentrale","Du hast die Befehlspalette geöffnet.","Command center","You opened the command palette.")
a("cable_mode",C6,"Kabelmodus","Du hast den Kabelmodus benutzt.","Cable mode","You used cable mode.")
a("tabs_all",C6,"Rundgang durch die Leiste","Du hast jeden Reiter der Seitenleiste besucht.","Tab tour","You visited every tab of the side panel.")
a("bank_add",C6,"Notizbuch","Du hast etwas in deine Bank gelegt.","Notebook","You put something into your bank.")
a("midi_map",C6,"MIDI-Lerner","Du hast einen Regler per MIDI gelernt.","MIDI learner","You learned a control via MIDI.")
a("rec_wav",C6,"Mitschnitt","Du hast eine Aufnahme gestartet.","Recording","You started a recording.")
a("export_first",C6,"Exportiert","Du hast Audio exportiert.","Exported","You exported audio.")
a("export_midi",C6,"MIDI-Export","Du hast MIDI exportiert.","MIDI export","You exported MIDI.")
a("first_save",C6,"Gespeichert","Du hast einen Tisch gespeichert.","Saved","You saved a table.")
a("saves_10",C6,"Sicherungsprofi","Zehnmal gespeichert.","Backup pro","Saved ten times.")
a("tour_done",C6,"Rundgang gemacht","Du hast den Rundgang durch Patchtable abgeschlossen.","Tour complete","You finished the Patchtable tour.")
# --- Ausdauer
a("play_10m",C7,"Zehn Minuten","Insgesamt zehn Minuten gespielt.","Ten minutes","Played for ten minutes in total.")
a("play_1h",C7,"Eine Stunde","Insgesamt eine Stunde gespielt.","One hour","Played for one hour in total.")
a("play_10h",C7,"Dauerspieler","Insgesamt zehn Stunden gespielt.","Long player","Played for ten hours in total.")
a("play_50h",C7,"Marathon","Insgesamt fünfzig Stunden gespielt.","Marathon","Played for fifty hours in total.")
a("days_3",C7,"Stammgast","An drei verschiedenen Tagen Patchtable benutzt.","Regular","Used Patchtable on three different days.")
a("days_7",C7,"Woche voll","An sieben verschiedenen Tagen Patchtable benutzt.","Full week","Used Patchtable on seven different days.")
a("days_30",C7,"Treue Seele","An dreißig verschiedenen Tagen Patchtable benutzt.","Loyal soul","Used Patchtable on thirty different days.")
a("streak_3",C7,"Drei in Folge","An drei Tagen hintereinander Patchtable benutzt.","Three in a row","Used Patchtable three days in a row.")
a("streak_7",C7,"Siebener-Serie","An sieben Tagen hintereinander Patchtable benutzt.","Seven-day streak","Used Patchtable seven days in a row.")
# --- Lernen
a("first_lesson",C8,"Schüler","Du hast deine erste Lektion abgeschlossen.","Student","You finished your first lesson.")
a("five_lessons",C8,"Dranbleiber","Fünf Lektionen abgeschlossen.","Sticking with it","Five lessons finished.")
a("ten_lessons",C8,"Fleißig","Zehn Lektionen abgeschlossen.","Diligent","Ten lessons finished.")
a("lessons_25",C8,"Streber","Fünfundzwanzig Lektionen abgeschlossen.","Overachiever","Twenty-five lessons finished.")
a("lessons_all",C8,"Lehrgang geschafft","Alle Lektionen abgeschlossen.","Course complete","Every lesson finished.")
a("chapter_first",C8,"Kapitel geschafft","Ein ganzes Kapitel abgeschlossen.","Chapter done","Finished a whole chapter.")
a("chapters_6",C8,"Halbzeit","Sechs Kapitel abgeschlossen.","Halftime","Six chapters finished.")
a("level_beginner",C8,"Einsteiger-Diplom","Alle Lektionen der Stufe Einsteiger abgeschlossen.","Beginner diploma","Finished every Beginner lesson.")
a("level_advanced",C8,"Fortgeschrittenen-Diplom","Alle Lektionen der Stufe Fortgeschritten abgeschlossen.","Advanced diploma","Finished every Advanced lesson.")
a("level_expert",C8,"Experten-Diplom","Alle Lektionen der Stufe Experte abgeschlossen.","Expert diploma","Finished every Expert lesson.")
a("view_advanced",C8,"Mehr Regler","Du nutzt die Ansicht „Fortgeschritten“.","More knobs","You use the “Advanced” view.")
a("expert",C8,"Experte","Du nutzt die Ansicht „Experte“.","Expert","You use the “Expert” view.")
# --- Online
a("account",C9,"Angemeldet","Du hast dich mit einem Konto angemeldet.","Signed in","You signed in with an account.")
a("published",C9,"Veröffentlicht","Du hast einen Tisch online veröffentlicht.","Published","You published a table online.")
a("publish_3",C9,"Stammautor","Drei Tische veröffentlicht.","Regular author","Published three tables.")
a("loaded_table",C9,"Aus der Bibliothek","Du hast einen Tisch aus der Bibliothek geöffnet.","From the library","You opened a table from the library.")
a("heart",C9,"Herzensgut","Du hast einem Tisch ein Herz gegeben.","Kind heart","You gave a table a heart.")
a("follow",C9,"Folgsam","Du folgst jemandem.","Follower","You follow someone.")
a("jam",C9,"Jam-Session","Du hast einen Jam-Raum betreten.","Jam session","You joined a jam room.")
# --- Sonstiges
a("theme_light",C10,"Heller Moment","Du hast das helle Farbschema probiert.","Bright moment","You tried the light color scheme.")
a("language",C10,"Weltenbummler","Du hast die Sprache der Oberfläche gewählt.","Globetrotter","You picked the interface language.")
a("ach_10",C10,"Sammler","Zehn Abzeichen gesammelt.","Collector","Collected ten badges.")
a("ach_25",C10,"Jäger","Fünfundzwanzig Abzeichen gesammelt.","Hunter","Collected twenty-five badges.")
a("ach_50",C10,"Veteran","Fünfzig Abzeichen gesammelt.","Veteran","Collected fifty badges.")
a("ach_all",C10,"Komplettist","Alle Abzeichen gesammelt – auch die geheimen.","Completionist","Collected every badge – even the secret ones.")
# --- Geheim
a("secret_silence",C11,"Stille","Du hast Play auf einem leeren Tisch gedrückt.","Silence","You pressed play on an empty table.",True)
a("secret_tabula_rasa",C11,"Tabula rasa","Du hast einen vollen Tisch komplett leergeräumt.","Clean slate","You cleared a full table completely.",True)
a("secret_dnb",C11,"Drum and Bass","174 BPM – der Klassiker.","Drum and bass","174 BPM – the classic.",True)
a("secret_house",C11,"House","128 BPM mit Kick auf jedem Viertel.","House","128 BPM with a kick on every beat.",True)
a("secret_all_mute",C11,"Totenstille","Alles stummgeschaltet, während der Takt läuft.","Dead silence","Everything muted while the clock runs.",True)
a("secret_rewind",C11,"Wieder von vorn","Zwanzigmal an den Anfang gespult.","Back to the top","Rewound to the start twenty times.",True)
a("secret_big_bank",C11,"Hamster","Zehn Dinge in deiner Bank gesammelt.","Hoarder","Collected ten things in your bank.",True)

if __name__ == "__main__":
    import json, re, sys
    ids=[x[0] for x in A]; assert len(ids)==len(set(ids)), [i for i in ids if ids.count(i)>1]
    def q(s): return '"'+s.replace('\\','\\\\').replace('"','\\"')+'"'
    out=["//! Erzeugt von gen/ach.py – Liste der Abzeichen (Kennung, Gruppe, Name, Beschreibung, geheim). Nicht von Hand ändern.","",
         "pub const DEFS: &[(&str, &str, &str, &str, bool)] = &["]
    for i,c,dn,dd,en,ed,s in A: out.append(f"    ({q(i)}, {q(c)}, {q(dn)}, {q(dd)}, {'true' if s else 'false'}),".replace(f", {'true' if s else 'false'}),", f", {'true' if s else 'false'}),"))
    out.append("];"); open(os.path.join(ROOT,'crates/pt-app/src/achievements_defs.rs'),'w').write("\n".join(out)+"\n")
    p=os.path.join(ROOT,'crates/pt-app/assets/i18n/en.json')
    d=json.load(open(p)); n=0
    for i,c,dn,dd,en,ed,s in A:
        for de,e in ((dn,en),(dd,ed)):
            if de not in d: d[de]=e; n+=1
    cats={C1:"Table",C2:"Rhythm",C3:"Harmony and tempo",C4:"Sound and modulation",C5:"Scenes and song",C6:"Handling",C7:"Endurance",C8:"Learning",C9:"Online",C10:"Other",C11:"Secret"}
    for k,v in cats.items():
        if k not in d: d[k]=v; n+=1
    for k,v in {"Geheimes Abzeichen":"Secret badge","Probiere etwas Ungewöhnliches aus.":"Try something unusual.","Gesamt":"Total"}.items():
        if k not in d: d[k]=v; n+=1
    raw=open(p).read()
    # keep the formatting: one entry per line
    lines=["{"]+[f" {json.dumps(k,ensure_ascii=False)}: {json.dumps(v,ensure_ascii=False)}," for k,v in d.items()]
    lines[-1]=lines[-1].rstrip(',')
    lines.append("}")
    open(p,'w').write("\n".join(lines)+"\n")
    print(len(A),"Abzeichen,",n,"neue Übersetzungen")
