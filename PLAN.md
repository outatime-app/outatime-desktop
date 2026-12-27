# Outatime - Piano

Nome prodotto: **Outatime**. Identificativo tecnico (repo, crate, cartella, installer, chiave di registro autostart): `outatime-desktop`. Dominio previsto: `outatime.app` (da verificare e registrare). Evitare grafica o riferimenti che richiamino il film da cui nasce il nome.

Desktop app Windows in Rust che sincronizza i calendari Google e mostra alert a schermo prima degli eventi, con bottone per entrare nel meeting. Vive nella tray di Windows.

## Obiettivi

1. Avvio automatico con Windows (tray, minimizzata).
2. Grafica pulita e professionale, stile "Paper": carta calda e inchiostro, un solo accento (rosso mattone) usato solo per l'urgenza, font di sistema (Segoe UI), niente glow, niente monospace diffuso, niente etichette maiuscole spaziate. Tema chiaro, scuro o "segui sistema" (impostazione Appearance). Prototipo approvato in M0.
3. Sync con Google Calendar (qualsiasi account, multi-account).
4. Alert prima dell'evento con link meeting (Meet, Zoom, Teams, Webex) e bottone Join.
5. Popup sul monitor principale, su tutti o su uno scelto (configurabile).
6. Configurabile: quali calendari mostrare, preavviso (anche multipli, per calendario), filtri.
7. Azioni sul popup (layout: Join a tutta larghezza, sotto una riga di bottoni): Close (nasconde fino al prossimo reminder), Dismiss (niente più alert per l'evento), Snooze (ricorda tra N min da ora, la durata è scritta sul bottone, es. "Snooze 2 min"), Postpone (sposta l'alert oltre l'inizio).
   - Durata snooze configurabile (1, 2, 5, 10 min). Non supera mai l'alert finale: durata effettiva = min(configurata, tempo mancante - soglia finale). Se resta meno di 30 s il bottone Snooze sparisce.
   - Alert finale: a 30 s dall'inizio (configurabile: off, 15, 30, 60 s) il popup si riapre sempre, a meno di Dismiss, con grafica più urgente (bordo e fondo in accento, "Starting now", secondi grandi, barra di progresso che scende fino a 0). In questa modalità restano Join, Postpone, Close, Dismiss. Dopo lo 0 mostra "Started ... s ago".
8. Installer.
9. Icona tray dinamica: mostra il tempo mancante al prossimo evento, leggibile (es. `2h`, `45m`, `<1m`), con colore che cambia per urgenza. Tooltip con titolo e orario esatto.
10. Doppio click sull'icona tray: apre un popover di dimensioni medie ancorato all'icona, con il prossimo evento del giorno e frecce per scorrere ai giorni successivi. Da lì si può entrare nel meeting.
11. Silenzio: giorni della settimana senza notifiche e fascia oraria muta (default 19:00-08:00, anche a cavallo della mezzanotte). Configurabili. Durante il silenzio nessun popup né suono; l'icona tray resta aggiornata.

12. Il popover mostra per ogni evento: ora di inizio e di fine, durata, calendario, link meeting. Click su un evento (o "Details" sulla card "Next") apre i dettagli nel browser predefinito, sulla pagina dell'evento (`htmlLink` di Google, con l'account giusto selezionato). Un'app calendario nativa non è prevista perché Google Calendar non ha deep link verso app desktop.
13. Colore per calendario: parte dal colore del calendario sul provider, modificabile nei settings (palette fissa). Mostrato come barra accanto all'evento nel popover e come pallino nel popup.
14. Duplicati tra calendari: **rimandato**. Per ora si evita scegliendo quali calendari importare per ogni account (non aggiungere il calendario di lavoro dentro l'account personale se l'account di lavoro è già collegato). Si valuta dopo l'uso reale.

## Deduplica eventi (idea rimandata, non in scope ora)

Se in futuro serve: chiave `iCalUID` + inizio istanza; si tiene la copia del calendario di cui si è organizzatore o invitato (è quello a cui l'evento appartiene davvero), altrimenti la prima della lista; nel modello dati lasciare `iCalUID` e `organizer`/`self` salvati così da poterlo aggiungere senza rifare la sync. Riordino dei calendari con drag and drop sarebbe necessario solo in quel caso. Note di dettaglio originali:

1. Chiave di identità: `iCalUID` + orario di inizio dell'istanza (per le ricorrenze l'`iCalUID` è uguale tra istanze, quindi serve anche l'inizio). Se manca (altri provider): titolo normalizzato + inizio + fine.
2. Tra le copie sceglie quella da mostrare, in quest'ordine:
   - il calendario in cui sei l'organizzatore (`organizer.self`) con impostazione "Organizer";
   - il calendario con l'ordine più alto nella lista dei calendari ("List order");
   - a parità, quello dell'account più vecchio.
3. Le altre copie non generano alert ma restano elencate come "also in ...". Se la copia scelta è in un calendario disattivato, si usa la prima copia in un calendario attivo.
4. Preavvisi e suoni seguono la configurazione del calendario scelto. Lo stato (dismiss, snooze, postpone) è per evento unificato, non per copia.
5. Impostazioni: "Merge duplicate events" (on di default) e "Keep the copy from" (Organizer / List order).
6. Caso da testare: calendario A con il calendario B aggiunto come "altro calendario" (stesso evento, stesso `iCalUID`), eventi ricorrenti con eccezioni, evento declinato in una copia e accettato nell'altra.

## Funzioni extra da includere

- Countdown anche dopo l'inizio (es. `-3m`) finché l'evento è in corso, sia nel popup sia nell'icona tray.
- Colore icona tray per urgenza (calmo, in arrivo, imminente, in corso).
- Silenzio rapido dal menu tray (es. "mute 1h", "mute fino a domani").
- Scorciatoia globale per entrare nel prossimo meeting.
- Suoni selezionabili per preavviso, volume, test dal settings.
- Mute per singolo evento e per intera serie.
- Nel popup: partecipanti, luogo, calendario di origine.
- Futuri (fuori MVP): annuncio vocale, riepilogo giornaliero.

## Decisioni prese

- Nome: Outatime, slug `outatime-desktop` (da verificare su GitHub e crates.io). Dominio `outatime.app`.
- Linguaggio: Rust. UI: **Slint** (pura Rust, niente webview).
- UI inglese, stringhe con `@tr()` dall'inizio per multilingua futura.
- Provider astratti dietro trait `CalendarProvider`: Google, Microsoft (Graph) e ICS; altri in futuro. Modello eventi interno unico.
- Token OAuth in Windows Credential Manager (`keyring`). Cache eventi e stato alert in SQLite.
- OAuth Microsoft: client pubblico (nessun secret, client id in `src/providers/microsoft.rs`), app registrata su Entra con redirect `http://127.0.0.1`, account personali e aziendali, scope `Calendars.Read User.Read offline_access`. App non verificata (account personale): alcuni tenant aziendali possono richiedere l'approvazione dell'amministratore.
- OAuth Google: installed-app, loopback + PKCE, scope sola lettura. Fare attenzione alla scadenza refresh token in modalità "Testing" (vedi rischi).
- Installer: Inno Setup, build automatica in CI.

## Stack

| Area | Scelta |
|---|---|
| UI | Slint |
| Async / HTTP | tokio, reqwest |
| OAuth | crate `oauth2` |
| Segreti | `keyring` |
| Storage | `rusqlite`, config TOML/JSON in `%APPDATA%` |
| Tray | `tray-icon` |
| Autostart | registro `HKCU\...\Run` (crate `auto-launch` o `windows`) |
| Monitor / finestre | winit via Slint + `windows` crate dove serve |
| Single instance | named mutex |
| Logging | `tracing` |

## Fasi

### M0 - Prototipo UI (fatto, in attesa di approvazione finale)
Popup alert (stato normale e alert finale), popover tray e finestra settings in Slint con dati finti, stile Paper, temi chiaro/scuro/sistema. Anteprima con `cargo run -- --view`; opzioni: `--view all|popup|popover|settings`, `--theme light|dark`, `--secs N`, `--freeze`, `--page N`, `--shot <cartella> --tag <nome>` per salvare screenshot.

### M1 - Scheletro app (completata)
Crate singolo con moduli (un workspace multi-crate si valuta solo se serve). Nessun dato reale: il popover continua a usare i dati finti.

Cosa include:
- **Single instance**: seconda istanza esce subito (mutex di Windows). Le modalità di anteprima (`--view`, `--shot`) la saltano.
- **Config** in `%APPDATA%\Outatime\config.toml` (serde + toml): appearance (system/light/dark), start with Windows, countdown nell'icona tray. Valori mancanti = default; file non valido = default + log, senza crash. Salvataggio a ogni modifica dai settings.
- **Logging** con `tracing`: file giornaliero in `%APPDATA%\Outatime\logs`, anche console in debug.
- **Autostart**: chiave `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` con `--minimized`. In build debug non si auto-registra all'avvio (solo se l'utente cambia il toggle), per non puntare all'exe di sviluppo.
- **Tray**: icona statica generata da codice (la dinamica con il tempo restante è M3b), menu click destro: Show schedule, Settings, Quit. Doppio click: apre il popover vicino all'icona (sopra se la taskbar è in basso, sotto se in alto).
- **Popover**: sempre in primo piano, senza icona in taskbar, si chiude quando perde il focus; il doppio click sull'icona mentre è aperto lo chiude (senza riaprirlo).
- **Finestra settings**: la X la nasconde, l'app resta in tray; Quit solo dal menu tray. Si apre a ogni avvio normale (exe/collegamento); con `--minimized` (autostart) resta solo in tray. Toggle General (autostart, countdown) e Appearance collegati alla config.
- Fuori scope: dati reali, scheduler, popup alert, clamp del popover ai bordi del monitor (M3b).

Verifica: build ok, clippy senza warning, test unitari su config (default, file parziale, file corrotto), avvio reale con tray visibile, doppio click, seconda istanza che esce, toggle autostart letto dal registro.

### M2 - Auth e sync Google
Obiettivo: collegare uno o più account Google, scaricare calendari ed eventi, tenerli sincronizzati in una cache locale. Nessun alert reale (M3). UI: solo la pagina Accounts e Calendars dei settings passa da dati finti a dati veri; il popover può già leggere il prossimo evento reale.

**Credenziali OAuth (client Google "Desktop app")**
- Il JSON scaricato da Google Cloud contiene client id e secret. Non va mai committato: sta in `secrets/google_client.json` (cartella in `.gitignore`).
- `build.rs` legge il file (o le variabili `OUTATIME_GOOGLE_CLIENT_ID` / `OUTATIME_GOOGLE_CLIENT_SECRET`, usate dalla CI come secret) e le incorpora nel binario con `cargo:rustc-env`. Senza file né variabili la build funziona ma "Add Google account" mostra "client OAuth non configurato".
- Nota: in un'app desktop il secret non è davvero segreto (si estrae dal binario); è accettato da Google per i client Desktop e la sicurezza regge su PKCE e sull'account dell'utente.
- Scope solo lettura: `calendar.calendarlist.readonly` (calendari) e `calendar.events.readonly` (eventi) più `openid email` per conoscere l'indirizzo dell'account. Il consent screen deve avere gli stessi scope.
- Stato dell'app su Google: se è "Testing" i refresh token scadono dopo 7 giorni. Per uso personale/aziendale: tipo Internal (Workspace) oppure "In production" non verificata (avviso "app non verificata" al consenso, accettabile). Da decidere prima del rilascio: per passare a produzione servono una home page e una pagina con le norme sulla privacy raggiungibili online (bozza in `PRIVACY.md`, da pubblicare con il repo GitHub o il sito). Fino ad allora l'app resta in Testing: il tuo account va tra gli utenti di prova e ogni 7 giorni serve Reconnect.

**Architettura**
- Moduli: `provider` (trait `CalendarProvider`: `account_info`, `list_calendars`, `sync_events(calendar, since) -> SyncResult`), `google` (implementazione), `auth` (OAuth + keyring), `store` (SQLite), `sync` (orchestrazione e polling), `model` (tipi interni indipendenti dal provider).
- Runtime: un thread dedicato con runtime tokio (`reqwest` + `rustls`); la UI Slint comunica con canali e `invoke_from_event_loop`. Nessuna chiamata di rete sul thread UI.
- Dipendenze nuove: `tokio`, `reqwest` (rustls), `keyring` 3 (il flusso OAuth + PKCE è scritto a mano, senza il crate `oauth2`), `rusqlite` (bundled), `serde_json`, `chrono` + `chrono-tz` (o `jiff`), `open` (apre il browser), `regex`.

**Login (Add Google account)**
1. Avvio di un listener su `127.0.0.1` con porta libera casuale; redirect `http://127.0.0.1:<porta>`.
2. Browser predefinito sull'URL di consenso con PKCE (S256) e `state` casuale, `access_type=offline`, `prompt=consent` (serve per avere sempre il refresh token).
3. Callback: verifica `state`, scambio del codice, lettura email dell'account, risposta al browser con una pagina breve "Puoi chiudere questa scheda".
4. Timeout 5 minuti e bottone Annulla nei settings. Stato "in attesa del browser" visibile.
5. Il refresh token va nel Credential Manager di Windows (`keyring`, servizio `Outatime`, utente = email). L'access token resta solo in memoria e si rinnova prima della scadenza.
6. Stesso account aggiunto due volte: aggiorna il token, non duplica. Rimozione account: cancella token, calendari ed eventi dell'account.
7. `invalid_grant` (token revocato o scaduto): account in stato "Serve nuovo accesso" con bottone Reconnect; la sync dell'account si ferma, le altre continuano.

**Calendari**
- `calendarList.list` (con paginazione): id, nome (`summaryOverride` se presente), `backgroundColor` come colore predefinito, `accessRole`, `primary`, `selected`, `timeZone`, `hidden`/`deleted`.
- Il colore scelto dall'utente (M0: ciclo tra la palette) si salva in DB e prevale su quello di Google; "ripristina colore Google" azzera l'override.
- Abilitazione per calendario: all'aggiunta dell'account sono attivi solo il calendario primario e quelli con `selected=true` su Google; gli altri sono spenti. Solo i calendari abilitati vengono sincronizzati.
- La lista calendari si aggiorna a ogni ciclo di sync (nuovi, rinominati, cancellati). Un calendario sparito da Google viene marcato rimosso, non cancellato subito.

**Sync eventi**
- `events.list` con `singleEvents=true` (le ricorrenze arrivano già espanse), `showDeleted=true` per ricevere le cancellazioni, `maxResults=250` con paginazione.
- Prima sync (full): finestra da 1 giorno fa a 60 giorni avanti (`timeMin`/`timeMax`); a fine paginazione si salva `nextSyncToken`.
- Sync successive: solo `syncToken` (con `syncToken` Google non accetta `timeMin`/`timeMax`; la finestra si mantiene lato locale cancellando gli eventi fuori range). Risposta 410 Gone: si butta il token e si rifà la full sync del calendario.
- Upsert per `(account, calendario, id evento)`; evento `status=cancelled` = rimozione. Tutto in transazione, token salvato solo a commit riuscito.
- Polling: ogni 5 minuti, più sync immediata all'avvio, dopo il login, dopo il resume da sleep e al click su "Sync now". Backoff esponenziale su errori di rete e 429/5xx (da 30 s fino a 10 min). Offline: la cache resta valida e leggibile.
- Estrazione link meeting al momento del salvataggio: `conferenceData.entryPoints` (video), `hangoutLink`, poi regex su `location` e `description` per Meet, Zoom, Teams, Webex. Si salvano tipo, URL e codice/PIN se presenti. Test unitari con esempi reali anonimizzati.

**Dati salvati (SQLite in `%APPDATA%\Outatime\outatime.db`)**
- Tabelle: `accounts`, `calendars` (con colore Google, override, abilitato, `sync_token`), `events` (i link meeting sono in una colonna JSON `links_json`), `attendees`; migrazioni numerate con `PRAGMA user_version`.
- `events`: `iCalUID`, `id`, `htmlLink`, `organizer`/`creator` (con `self`), il proprio `responseStatus`, `start`/`end` in UTC più fuso originale e flag all-day, `location`, `description`, `status`, `recurringEventId`, `attachments`, `transparency`, `visibility`, `eventType`, `updated`, e il JSON originale (`raw`) accanto ai campi normalizzati.
- `attendees`: nome, email, `responseStatus`, `organizer`, `self`, `optional`, `resource`. La UI non li mostra ancora; decisione rimandata (sezione espandibile).
- Deduplica tra calendari: non in questa fase (vedi "Deduplica eventi").

**Settings e popover**
- Accounts: lista reale con stato (Connected / Syncing / Serve nuovo accesso / Errore con messaggio breve), ultima sync, Remove, Reconnect, Add Google account, Sync now.
- Calendars: elenco per account con toggle abilitato e colore; modifiche salvate subito e sync dei calendari appena abilitati.
- Popover: prossimo evento e lista "Later today" dalla cache reale per il giorno selezionato (ora di inizio, fine, durata, colore calendario, tag del link). Click su un evento apre `htmlLink` nel browser. Eventi in corso inclusi finché non finiscono. Il tray non cambia (M3b).

**Fuori scope**: scheduler e popup, silenzio, deduplica, icona tray dinamica, altri provider, scrittura sul calendario (l'app è sola lettura).

**Verifica**
- `cargo test`: parsing di risposte reali anonimizzate (evento semplice, all-day, ricorrente espanso, con Meet, con Zoom in descrizione, cancellato, con invitati), upsert/cancellazione su DB in memoria, gestione 410, backoff, estrazione link.
- Provider simulato (server HTTP locale o trait finto) per testare il ciclo di sync senza rete.
- Prova reale con l'account dell'utente: login, due account, calendari abilitati/disabilitati, modifica di un evento su Google e comparsa dopo il polling, revoca del token dal pannello Google e passaggio a "Serve nuovo accesso", riavvio dell'app con cache e senza rete.
- Controlli di sicurezza: nessun token o secret nei log né nel repo (`git grep` sul client secret), refresh token presente solo nel Credential Manager.

### M3 - Scheduler e popup reale (completata)
Calcolo prossimo alert, timer, popup con countdown (anche negativo dopo l'inizio), estrazione link meeting, bottone Join, azioni Close/Dismiss/Snooze/Postpone con stato persistente. Logica di silenzio (giorni + fascia oraria, finestra a cavallo di mezzanotte) applicata allo scheduler.

**Implementato**: scheduler.rs (funzioni pure: alert per ogni preavviso e alert finale, catch-up fino a 5 min dopo l'inizio, snooze mai oltre l'alert finale, esclusi eventi tutto-il-giorno, rifiutati e cancellati), quiet.rs (giorni e fascia muta a cavallo di mezzanotte; un alert silenziato non si perde: se la fascia finisce prima dell'evento appare subito dopo), stato persistente in SQLite (lert_state: dismissed, snooze, postpone, alert già mostrati; si azzera se l'evento si sposta), lerts.rs (popup reale con coda per più eventi, Join/Close/Dismiss/Snooze/Postpone, controllo ogni 5 s). Postpone = il popup ricompare postpone_minutes (5) dopo l'inizio. Config nuova con default: lead_minutes=[10], inal_alert_secs=30, snooze_minutes=2, postpone_minutes=5, quiet 19:00-08:00; l'interfaccia per modificarli arriva in M5. Popup centrato sul monitor principale (scelta monitor in M4). OUTATIME_DATA_DIR sposta la cartella dati (prove e uso portabile).

### M3b - Tray dinamica e popover (completata)
Icona tray che renderizza il tempo mancante (ore/minuti) e cambia colore per urgenza, aggiornata ogni minuto (ogni secondo sotto 1 min). Tooltip. Doppio click: popover medio ancorato all'icona con prossimo evento del giorno, frecce per navigare i giorni, bottone Join. Menu tray con mute rapido.

**Implementato**: icona tray con il tempo al prossimo evento (45m, 2h, 3d, <1m, ! nei 5 minuti dopo l'inizio), font a pixel 3x5 disegnato in un quadrato arrotondato; colore per urgenza (indaco normale, ocra sotto i 10 min, rosso mattone sotto i 2 min), aggiornata ogni 15 s; icona statica quando non ci sono eventi o il countdown è spento. Tooltip con titolo e tempo mancante. Voce di menu Mute alerts for 1 hour (spunta, si toglie da sola alla scadenza; niente alert mostrati né consumati durante il mute). Popover tenuto dentro il monitor dell'icona (anche multi-monitor, con scostamento). In Settings le pagine Alerts, Quiet hours e General hanno Restore defaults, e Alerts e Quiet hours ora salvano davvero nel config.

**Aggiornamento post-M3b**: Postpone ora apre un menu sopra il bottone (2/5/10 min da adesso, con l'ora di ritorno; le scelte oltre la fine dell'evento spariscono). Se il ritorno cade dopo l'alert finale, i promemoria saltati non scattano. Il selettore colore dei calendari ha 12 colori, hex personalizzato e Use calendar default.

### M4 - Multi-monitor e comportamento finestre (completata)

**Implementato**: "Show alert on" in Alerts (Primary / All screens / Choose, con scelta dello schermo salvata per nome di monitor; se non è collegato, torna al primario). Con All screens c'è un popup per monitor, tutti legati allo stesso alert: un'azione su uno chiude gli altri. Popup centrato sul monitor scelto. Al primo avvio la finestra non esiste ancora, quindi il posizionamento viene ripetuto dopo 200 ms. Verificato nel log con 2 monitor; l'aspetto a schermo non è stato visto (schermo bloccato).
Modalità primario / tutti / specifico, sempre in primo piano, più popup in coda, gestione fullscreen, suoni.

### M5 - Settings completi (completata)

**Implementato**: pagina Alerts completa e salvata nel config: lead, snooze, alert finale, scelte di Postpone (2/5/10/15/30), schermo, suono (Chime/Pulse/Silent, generati in codice e riprodotti da memoria; l'anteprima suona alla scelta) e filtri (solo con link, salta tutto il giorno, salta rifiutati; applicati dallo scheduler). Ogni calendario può avere i propri lead (pannello colore, `Use default` per tornare ai globali; colonna `lead_minutes`, migrazione 3; lista vuota = nessun promemoria prima dell'inizio). Le impostazioni scorrono se la finestra è bassa. Verificato con evento finto: lead 5 min del calendario, nessun alert a 8 min e alert a 4 min; il suono parte senza errori (non ascoltato).
Selezione calendari per account, preavvisi per calendario, filtri (all-day, declinati, solo con link), suoni, multi-account, tema. Sezione "Silenzio": giorni senza notifiche e fascia oraria muta (default 19:00-08:00). Scorciatoia globale, mute per evento/serie.

### M6 - Robustezza (completata)

**Implementato**: database corrotto messo da parte (`.bad-<ora>`) e ricreato, con `quick_check` all'apertura (i dati si riscaricano; si perde solo lo stato degli alert); config non valido copiato in `config.toml.bad` prima di usare i default; log più vecchi di 14 giorni eliminati all'avvio; opzione `Hold reminders in full screen` (app a schermo intero, presentazione o occupato: i promemoria aspettano, l'alert finale esce comunque); tooltip tray con avviso se manca l'account, serve riaccedere o l'ultimo sync ha più di un'ora. Test sul risveglio da sleep (un solo alert, niente ripetizioni, silenzio se troppo tardi, orologio indietro, evento spostato). Già presenti da M2/M3: rilevamento sleep nel sync, backoff, stato `reauth` con Reconnect, errori nelle Settings. Verificato con DB e config corrotti: l'app parte e recupera.
Resume da sleep, offline, token scaduti/revocati, alert mancati, errori mostrati in UI, test su scheduler ed estrazione link.

**Privacy mode** (aggiunto dopo M6): voce nel menu del tray e interruttore in General. Con la modalità attiva popup, popover e tooltip del tray mostrano solo "Meeting" (niente titolo, calendario, account, orari, provider del link); un'icona a occhio nel popup e nel popover mostra i dettagli finché lo si lascia aperto. Non nasconde le finestre alla cattura dello schermo.

**Icona**: orologio con lancetta e doppia freccia arancione su fondo chiaro (file `.ico` fornito dal designer, con le dimensioni da 16 a 256). I png in `assets/icon/` (`icon-16.png` … `icon-256.png`) e `outatime.ico` sono estratti da quel file. Usata per il tray quando non c'è un evento, per la finestra Settings, per il README e per l'exe (con nome prodotto e descrizione, tramite `winresource`) e per l'installer.

### M7 - Installer e release (completata, da provare con una vera release)
Inno Setup, icona, versioning, CI che produce l'installer a ogni tag, aggiornamento in-place, uninstall pulito.

**Implementato**
- `installer/outatime.iss`: installazione per utente (nessun UAC, quindi gli aggiornamenti sono silenziosi), collegamento nel menu Start, opzioni desktop e avvio con Windows, chiusura dell'app in esecuzione. Alla disinstallazione chiede se rimuovere anche impostazioni, account e log (`outatime-desktop.exe --cleanup` cancella token nel Credential Manager, voce di avvio automatico, config, database e log).
- `.github/workflows/release.yml`: su tag `vX.Y.Z` controlla che coincida con `Cargo.toml`, esegue i test, compila, crea l'installer, lo firma e pubblica la release con le note generate dai commit.
- Aggiornamento automatico (`src/update/`): all'avvio (dopo 15 s) e ogni 24 h l'app legge le release del repository e mostra in General la versione nuova con il riquadro "What's new" (note di tutte le versioni saltate). Con un clic su "Install and restart" scarica l'installer, verifica la firma Ed25519 con la chiave pubblica incorporata (`assets/update_pubkey.txt`) e lo avvia in modo silenzioso; l'app si chiude e viene riaperta nel tray. Accetta solo asset del repository stesso, ignora le bozze, non installa mai senza clic. Versioni `X.Y.Z-alpha.N`, `-beta.N`, `-rc.N` (ordine: alpha < beta < rc < stabile): chi usa una versione stabile non vede mai le pre-release, chi usa una pre-release vede anche le successive pre-release e la stabile. Interruttore per disattivare il controllo.
- Versione: unica fonte `Cargo.toml`; la CI rifiuta un tag diverso.

**Rilascio, una tantum**
1. Repository pubblico su GitHub. Secret del repository: `UPDATE_SIGNING_KEY` (contenuto di `secrets/update_private.key`), `GOOGLE_CLIENT_ID` e `GOOGLE_CLIENT_SECRET` (dal file `secrets/google_client.json`).
2. Per ogni versione: alzare `version` in `Cargo.toml` (es. `0.1.0-alpha.2`), commit, `git tag v0.1.0-alpha.2`, `git push --tags`. La CI accetta `vX.Y.Z` e `vX.Y.Z-(alpha|beta|rc).N` e pubblica le versioni con suffisso come pre-release.
3. Le build locali non hanno il repository: `OUTATIME_UPDATE_REPO=owner/nome` a build-time lo abilita; senza, il controllo è spento.
4. Senza certificato di code signing Windows mostra l'avviso SmartScreen alla prima installazione.

### Lingue (aggiunta dopo M7)
Italiano, spagnolo, francese e tedesco oltre all'inglese. Default: lingua di Windows (`GetUserDefaultLocaleName`), se non è tra quelle disponibili si usa l'inglese. Si cambia in General > Language, subito e senza riavvio (anche menu del tray, popup e popover). Testi `.slint` con `@tr(...)` compilati dai cataloghi `lang/<codice>/LC_MESSAGES/outatime-desktop.po`; testi costruiti in Rust con `t!(...)` (`src/i18n.rs`) dagli stessi file. Un test verifica che ogni testo sia presente in ogni lingua con gli stessi segnaposto `{}`. Orologio a 12 ore solo in inglese, date e giorni localizzati con chrono.

### Futuro
Provider Outlook/altri, traduzioni.

## Rischi e note

- **Refresh token Google in modalità Testing scadono dopo 7 giorni.** Valutare app Internal (se Workspace) o "In production" non verificata. Serve creare progetto Google Cloud e client OAuth Desktop.
- Client id/secret non committati nel repo.
- Popup sopra app fullscreen: limiti Windows, opzione "non disturbare in fullscreen".
- Icona tray 16x16 / 32x32: testo da renderizzare a mano (bitmap font o testo rasterizzato) e verificare la leggibilità a vari DPI e con tema chiaro/scuro della taskbar. Il formato breve (`2h`, `45m`) serve proprio a questo.
- Posizionare il popover vicino all'icona tray richiede la posizione dell'icona (Shell_NotifyIconGetRect) e la gestione di taskbar in alto/laterale e più monitor.
- Il silenzio nella fascia notturna deve gestire l'attraversamento della mezzanotte e il cambio ora legale.
- Licenza Slint: si usa la licenza royalty-free 2.0 (il progetto � MIT, quindi non la GPL). Richiede di dichiarare l'uso di Slint: riga nel README; se si aggiunge una pagina About o un sito, metterci il badge "Made with Slint" o il widget `AboutSlint`. Le altre dipendenze sono MIT/Apache/BSD/Zlib/Unicode (una MPL-2.0 a livello di file, `option-ext`): nessun obbligo oltre al testo delle licenze.
- Google OAuth: fino alla verifica dello scope Calendar l'app resta in modalit� Testing (solo utenti di prova, token a 7 giorni). Richiede dominio, privacy policy pubblica e video; il dominio `outatime.app` non � ancora acquistato, la verifica attende quello (la pagina GitHub del repo pu� bastare per l'inizio, ma Google di solito vuole un dominio proprio).

## Metodo di lavoro

Fase per fase: prima di implementare ogni milestone si scrive il dettaglio (task, struct, edge case), si approva, poi si implementa.
