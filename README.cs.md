# TimeLapse

[English](README.md)

TimeLapse je aplikace pro macOS a Windows pro tvorbu časosběrů ze složky fotografií. Vyrovnává krátké výkyvy jasu a skoky expozice, umožňuje upravovat fotografie pomocí záchytných fotek a slučovat série různých expozic do HDR. Úpravy se ukládají do projektu `.timelapse`. Originální fotografie zůstávají beze změny.

![Odstranění blikání v aplikaci TimeLapse: původní a vyhlazená křivka jasu](docs/obrazky/deflicker.png)

![Úpravy snímku s histogramem a časovou osou](docs/obrazky/upravy.png)

## Instalace

Potřebujete Mac s čipem Apple Silicon a macOS 26 nebo novějším. Z vydání TimeLapse si stáhněte ZIP pro macOS, rozbalte ho a přesuňte `TimeLapse.app` do složky Aplikace.

Pokud macOS při prvním spuštění zastaví aplikaci bez notarizace, otevřete **Nastavení systému → Soukromí a zabezpečení → Přesto otevřít** a potvrďte otevření. Tlačítko se objeví po prvním pokusu o spuštění. Aplikaci stahujte z vydání projektu, kterému důvěřujete.

Pro 64bitové Windows najdete mezi soubory vydání TimeLapse 1.5.1 na GitHubu instalátor `TimeLapse-1.5.1-Windows-instalace.exe` a ZIP `TimeLapse-1.5.1-Windows.zip`. Sestavení není podepsané, takže SmartScreen může zobrazit varování. ProRes ve Windows není dostupný. Windows používají jiný dekodér RAW než macOS, takže se tóny mohou mírně lišit. Od verze 1.3.0 se aplikace ve Windows aktualizuje sama. Z verzí 1.2.x přejděte na 1.5.1 pomocí instalátoru.

Od verze 1.1.0 je aplikace v češtině a angličtině. V **Nastavení → Jazyk** ponechte **Podle macOS** (ve Windows **Podle Windows**) nebo vyberte **Čeština** či **English**.

## První časosběr

1. Ve **Fotkách** otevřete složku s fotografiemi a zkontrolujte pořadí a chyby načítání. Uložte projekt a ponechte složku s originály.
2. **HDR** se v liště zobrazí jen u seskupených sérií expozic. Seskupení zkontrolujte nebo použijte **Složit série…** ve **Fotkách**.
3. V kroku **Ořez** nastavte výřez, poměr stran a natočení pro celé video.
4. V kroku **Záchytné** nastavte počet záchytných fotek. Aplikace je rozmístí po sekvenci a jejich značky můžete posunout na časové ose.
5. V kroku **Úpravy** upravte vzhled záchytných fotek ručně nebo Asistentem.
6. V **Rozpočítání** použijte **Skript** pro rovnoměrný průběh změn nebo **AI** pro přizpůsobení rychlosti přechodů vývoji světla. Úpravy jediné záchytné fotky platí pro celou sekvenci.
7. V kroku **Blikání** klikněte na **Odstranit blikání** a výsledek přehrajte.
8. V kroku **Vyrovnání** zvolte profil podle pohybu kamery, pokud záběr potřebuje stabilizaci.
9. V **Exportu** vyberte rozlišení, snímkovou frekvenci a formát. Pro první kontrolu můžete použít Full HD a H.264.

Od verze 1.1.0 můžete v místní nabídce snímku vybrat **Začátek zde** nebo **Konec zde**. V tabulce snímků klikněte na první snímek rozsahu, s klávesou Shift klikněte na poslední a v místní nabídce zvolte **Vynechat vybrané**.

Máte-li alespoň dvě záchytné fotky, v kroku **Úpravy** na ně přenesete aktuální úpravy tlačítkem **Na všechny záchytné**. V nabídce **Vzhledy** pomocí **Uložit aktuální…** uložíte nastavení vzhledu pro pozdější použití.

Editor má křivky RGB a barevné kruhy pro stíny, střední tóny, světla a celý obraz. Nabízí také texturu, poloměr a maskování doostření, potlačení barevného šumu, filmové zrno a tvar vinětace. Pro automatické úpravy světla použijte **Automaticky** v části **Světlo**.

Na jednu záchytnou fotku můžete použít až šest přechodových nebo eliptických masek. Každou masku můžete omezit na rozsah jasu. Masky se mezi záchytnými fotkami posouvají. Odstranění skvrn na snímači platí pro celou sekvenci.

V kroku **Export** nabízí volba **Pro co to bude** možnosti **Vlastní**, **YouTube**, **YouTube Shorts**, **Instagram Reels**, **Instagram příspěvek 4:5** a **Instagram čtverec**. V nabídce **Otočení** vyberte **Bez otočení**, **Doprava o 90°**, **180°** nebo **Doleva o 90°**. U Shorts a předvoleb pro Instagram použijte posuvník **Poloha výřezu**. Náhled zvýrazní oblast, která zůstane, a ztmaví okraje, které se oříznou.

V kroku **Export** zapněte **Jen úsek**, pokud chcete vyexportovat pouze ukázku v délce až pěti sekund od aktuálního snímku. Při dlouhém zpracování aplikace udržuje Mac vzhůru. Volba **Prolnutí konce se začátkem** udělá z videa smyčku: začátek se na konci prolne přes závěr a spoj není vidět. Délku nastavíte od 1 do 30 sekund.

## FullAuto

Při importu zaškrtněte **FullAuto** a vyberte Claude, ChatGPT nebo **Místní AI**. Panel ukazuje průběh jednotlivých kroků. Běh můžete zastavit a později obnovit. Hotové úpravy zůstanou.

V závěrečném **Porovnání před a po** přetáhněte dělicí čáru a přehrajte sekvenci. Tlačítko **Dál: export** otevře nastavení exportu. Export spustíte sami.

## Odstranění blikání

V kroku **Blikání** se měří jas upravených fotek. Aplikace vyrovnává skoky expozice a vyhlazuje krátkodobé výkyvy. Vyšší **Citlivost** vyhladí i pomalejší změny světla. Cílovou křivku můžete upravit tažením bodů myší. Dvojklik bod smaže.

Jako **Zdroj jasu** použijte **Celá fotka**, **Vybraná oblast** nebo **Nebe**. Oblast vyznačíte tažením v náhledu. Obloha se hledá bez neuronové sítě. U záběrů lesa bez viditelné oblohy nebo při pohledu shora se jas oblohy neměří. Pokud ji aplikace nenajde, měří celou fotku.

V části **Upřesnit** můžete označit střih, záměrnou změnu světla nebo skok expozice, který aplikace sama nenašla.

## Vyrovnání

V kroku **Vyrovnání** vyberte **Stativ**, **Kolejnice**, **Stativ ve větru** nebo **Dron**. **Stativ ve větru** měří pohyb jen podle pevných míst v záběru, takže ho neruší větve, voda ani mraky. Když jich najde málo, použije výpočet pro **Stativ**. Profil **Kolejnice** zachovává plynulý pohyb kamery. Profil **Dron** vyhladí let, ale drží se skutečné dráhy, takže nenaklání obzor a dokresluje jen úzké okraje. Můžete u něj zapnout **Dokreslit okraje pomocí AI** nebo **Narovnat obraz**. Když se dron prudce otočí jinam, panel nabídne **Vystřihnout otočku**. Vystřižená část je na časové ose červená, do exportu se nedostane a kdykoli ji můžete vrátit. FullAuto ji vystřihne samo.

## Chybějící a poškozené snímky

Když fotoaparát snímek vynechal nebo fotku zkazil pták či světla auta, aplikace vytvoří nový ze sousedních. Klepněte pravým tlačítkem na snímek na časové ose a zvolte **Označit jako poškozený a vytvořit nový**, nebo **Vložit chybějící snímek za tento**. Nečitelné a poškozené fotky i mezery v časech pořízení najde aplikace sama a krok Fotky nabídne jejich nahrazení. Originály se nemění a poškozený snímek můžete kdykoli vrátit.

Nejlépe to funguje u jednoho až tří snímků po sobě. Lodě, lidé a další věci, které se mezi fotkami posunou daleko, převezme aplikace celé z bližší fotky, takže se v tom místě na okamžik zastaví. Vytvořené snímky mají na ose modrý proužek.

## HDR

Pokud fotoaparát střídal expozice, TimeLapse navrhne skupiny po dvou až devíti snímcích. Zkontrolujte jejich pořadí a úplnost. Aplikace snímky zarovná a sloučí. V místech s pohybem použije referenční expozici. Volbou **Jen prostřední** použijete z každé série jen prostřední expozici, jako byste fotili jednou, a kdykoli se vrátit ke sloučení. Jednu skupinu můžete zpracovat i samostatně a uložit jako TIFF nebo JPG. Sloučení JPG je přibližné, protože fotoaparát už upravil tóny.

## Asistent

V kroku **Úpravy** Asistent navrhuje změny jen pro záchytné fotky, se kterými pracujete. V ručním postupu si návrh prohlédnete před potvrzením.

Asistent je volitelný. Vyberte Claude, ChatGPT nebo lokální AI. Při přihlášení ke Claude nebo ChatGPT otevře nástroj Claude Code nebo Codex oficiální přihlašovací stránku příslušné služby. Tam můžete zvolit Google. Oficiální nástroj musí být na Macu nainstalovaný a služba vyžaduje účet s příslušným předplatným. TimeLapse vaše heslo nikdy neuvidí.

Lokální AI běží přes Ollamu na tomto Macu bez účtu. Fotky zůstávají na Macu. Doporučený model je `gemma4:e4b` a má asi 9,5 GB. Mění jen základní posuvníky. Masky ani barevné tónování neupravuje.

U Claude a ChatGPT dostane vybraná služba vaše zadání, údaje o sekvenci a křivku jasu. V ručním postupu může s vaším souhlasem dostat zmenšené náhledy bez metadat. Při zapnutí FullAuto dialog upozorní na odeslání zmenšených náhledů záchytných fotek. Originály zůstávají na počítači.

## Aktualizace a omezení

Aktualizace se hledají při spuštění a každých 24 hodin ve veřejných vydáních na GitHubu. U staženého balíčku aplikace ověří kontrolní součet, na macOS i verzi, identifikátor a podpis. Neuložená práce odloží restart.

Podpora RAW závisí na fotoaparátu a dekodéru macOS. Dostupná rozlišení a formáty videa závisejí na kodéru v Macu. HDR je určené pro slučování fotografií, video se exportuje v Rec.709. Aplikace neobsahuje vrstvy, titulky, hudbu ani zpomalování pomocí optického toku.

Na macOS v HEVC nebo ProRes můžete exportovat až do 8K. H.264 má limit 7680 × 4320. Pro 16K použijte ProRes. Zvětšení nepřidá detaily. Pro 16K se doporučuje 16 GB paměti. Snímek v 16K ProRes zabere podle poměru stran asi 60 až 75 MB.

Projekty uložené s novými funkcemi verze 1.4.0 a novější starší verze neotevřou.

## Klávesové zkratky

| Klávesa | Akce |
| --- | --- |
| ⌘N | Nový projekt z fotografií |
| ⌘O | Otevřít projekt |
| ⌘S | Uložit projekt |
| ⇧⌘S | Uložit projekt jako |
| ⌘Z | Zpět |
| ⇧⌘Z | Vpřed |
| Mezerník | Přehrát nebo pozastavit |
| ← / → | Předchozí nebo další snímek |
| K | Přidat aktuální fotku mezi záchytné nebo ji odebrat |
| ⌘1 až ⌘9 | Přejít na viditelný krok v pořadí zleva |
| ⌘E | Export |
| B | Přepnout zobrazení před úpravami a po nich |
| ? | Přehled všech zkratek |

## Sestavení ze zdrojů

Na Macu s Apple Silicon a macOS 26 potřebujete příkazové nástroje Xcode, Python 3 a Rust s Cargo, rustfmt a Clippy. Z kořene projektu spusťte:

```sh
cargo fetch --locked
scripts/zkontroluj.sh
scripts/sestav.sh
```

Aplikace a ZIP vzniknou v `dist/`. Skript vypíše SHA-256 archivu. Výchozí podpis je místní podpis ad hoc. Pro podpis vlastním certifikátem nastavte `TIMELAPSE_SIGN_ID`. Přehled závislostí obnovíte příkazem `scripts/licence.sh`.
