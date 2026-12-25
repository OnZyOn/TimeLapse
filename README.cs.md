# TimeLapse

[English](README.md)

TimeLapse je aplikace pro macOS a Windows pro tvorbu časosběrů ze složky fotografií. Vyrovnává krátké výkyvy jasu a skoky expozice, umožňuje upravovat fotografie pomocí vzorových fotek a slučovat série různých expozic do HDR. Úpravy se ukládají do projektu `.timelapse`. Originální fotografie zůstávají beze změny.

![Odstranění blikání v aplikaci TimeLapse: původní a vyhlazená křivka jasu](docs/obrazky/deflicker.png)

![Úpravy snímku s histogramem a časovou osou](docs/obrazky/upravy.png)

## Instalace

Potřebujete Mac s čipem Apple Silicon a macOS 26 nebo novějším. Z vydání TimeLapse si stáhněte ZIP pro macOS, rozbalte ho a přesuňte `TimeLapse.app` do složky Aplikace.

Pokud macOS při prvním spuštění zastaví aplikaci bez notarizace, otevřete **Nastavení systému → Soukromí a zabezpečení → Přesto otevřít** a potvrďte otevření. Tlačítko se objeví po prvním pokusu o spuštění. Aplikaci stahujte z vydání projektu, kterému důvěřujete.

Pro 64bitové Windows najdete mezi soubory vydání TimeLapse 1.3.0 na GitHubu instalátor `TimeLapse-1.3.0-Windows-instalace.exe` a ZIP `TimeLapse-1.3.0-Windows.zip`. Sestavení není podepsané, takže SmartScreen může zobrazit varování. ProRes ve Windows není dostupný. Windows používají jiný dekodér RAW než macOS, takže se tóny mohou mírně lišit. Verze 1.2.0 a 1.2.1 se ve Windows samy aktualizovat neumějí. Verzi 1.3.0 nainstalujte instalátorem.

Od verze 1.1.0 je aplikace v češtině a angličtině. V **Nastavení → Jazyk** ponechte **Podle macOS** (ve Windows **Podle Windows**) nebo vyberte **Čeština** či **English**.

## První časosběr

1. V kroku **Fotky** otevřete složku s fotografiemi. Zkontrolujte pořadí snímků a případné chyby při načítání.
2. Uložte projekt. Uchovejte také složku s originály, na kterou projekt odkazuje.
3. Pokud jste fotografovali v sériích různých expozic, zkontrolujte jejich seskupení v kroku **HDR**. Krok **HDR** se v liště zobrazí pro seskupené série expozic. V kroku **Fotky** ho můžete otevřít tlačítkem **Složit série…**.
4. V kroku **Úpravy** nastavte vzhled a podle potřeby přidejte vzorové fotky. TimeLapse hodnoty mezi vzorovými fotkami plynule dopočítá.
5. V kroku **Blikání** klikněte na **Odstranit blikání**. V části **Upřesnit** zkontrolujte skoky expozice a porovnejte původní, cílovou a opravenou křivku. Výsledek přehrajte.
6. V kroku **Export** vyberte rozlišení, snímkovou frekvenci a formát. Pro první kontrolu můžete použít Full HD a H.264. Podle možností Macu jsou k dispozici také HEVC, ProRes a sekvence JPG nebo TIFF. Pokud je odstranění blikání zapnuté u sekvence s více než jedním snímkem a výsledek chybí nebo je zastaralý, tlačítko **Odstranit blikání a exportovat** nejprve odstraní blikání a pak spustí export.

Od verze 1.1.0 můžete v místní nabídce snímku vybrat **Začátek zde** nebo **Konec zde**. V tabulce snímků klikněte na první snímek rozsahu, s klávesou Shift klikněte na poslední a v místní nabídce zvolte **Vynechat vybrané**.

Máte-li alespoň dvě vzorové fotky, v kroku **Úpravy** na ně přenesete aktuální úpravy tlačítkem **Na všechny vzorové**. V nabídce **Vzhledy** pomocí **Uložit aktuální…** uložíte nastavení vzhledu pro pozdější použití.

Od verze 1.2.0 můžete upravovat sekvenci pomocí vzorových fotek podobně jako v LRTimelapse. V pásu nebo tabulce snímků vyberte jednu nebo více fotek kliknutím s klávesou Command. Rozsah vyberte kliknutím s klávesou Shift. Pravým tlačítkem otevřete nabídku, zvolte **Označit jako vzorové** a vzorové fotky upravte ručně nebo pomocí AI. Mezi vzorovými fotkami se úpravy plynule mění automaticky.

Editor má křivky RGB a barevné kruhy pro stíny, střední tóny, světla a celý obraz. Nabízí také texturu, poloměr a maskování doostření, potlačení barevného šumu, filmové zrno a tvar vinětace. Pro automatické úpravy světla použijte **Automaticky** v části **Světlo**.

Na jednu vzorovou fotku můžete použít až šest přechodových nebo eliptických masek. Každou masku můžete omezit na rozsah jasu. Masky se mezi vzorovými fotkami posouvají. Odstranění skvrn na snímači platí pro celou sekvenci.

V kroku **Úpravy** otevřete část **Stabilizace** pod kartou **Vzorové fotky** a klikněte na **Vyrovnat roztřesený záběr**. Aplikace sama pozná, jestli kamera stála, nebo jela, a režim můžete přepnout. TimeLapse změří, jak se kamera mezi fotkami pohnula, a v celé sekvenci opraví natočení, posuny, měřítko, perspektivu i zkreslení objektivu. Aplikace výsledek zkontroluje, chybná měření sama opraví a ukáže, o kolik neklid obrazu klesl. Pokud je záběr už klidný a vyrovnání by ho zhoršilo, nechá ho vypnuté. Volba **Dokreslit okraje** zachová celý obraz bez přiblížení. Chybějící okraje aplikace doplní, kde to jde, ze sousedních snímků. Zbytek dokreslí vlastní malá síť, která se učí ze záběru na tomto počítači. Při dokreslování se nic nestahuje ani neodesílá. Stejně vyrovnáte i stativ, se kterým pohnul vítr, nebo jízdu po kolejnici: rovnoměrný pohyb zůstane, zmizí jen chvění. Předměty hodně blízko letícího dronu se mohou proti pozadí dál posouvat, protože jsou vidět z jiného místa.

V kroku **Export** nabízí volba **Pro co to bude** možnosti **Vlastní**, **YouTube**, **YouTube Shorts**, **Instagram Reels**, **Instagram příspěvek 4:5** a **Instagram čtverec**. V nabídce **Otočení** vyberte **Bez otočení**, **Doprava o 90°**, **180°** nebo **Doleva o 90°**. U Shorts a předvoleb pro Instagram použijte posuvník **Poloha výřezu**. Náhled zvýrazní oblast, která zůstane, a ztmaví okraje, které se oříznou.

V kroku **Export** zapněte **Jen úsek**, pokud chcete vyexportovat pouze ukázku v délce až pěti sekund od aktuálního snímku. Při dlouhém zpracování aplikace udržuje Mac vzhůru.

## Odstranění blikání

Odstranění blikání měří změny jasu mezi snímky. Nejprve samostatně vyrovná skoky expozice a potom vyhladí zbylé výkyvy na upraveném obraze. Dlouhodobý průběh světla, například při západu slunce, má zůstat patrný.

- **Měřené oblasti.** Zvolte část scény s čitelnou kresbou, kde se málo pohybují lidé, auta nebo mraky. Vyhněte se přepalům a téměř černým místům.
- **Hladkost.** Začněte na 30 snímcích. Vyšší hodnota tlumí pomalejší kolísání, takže může potlačit i skutečnou změnu světla.
- **Skoky expozice.** Údaje EXIF pomáhají najít kandidáty a obraz určí skutečnou velikost skoku. Bez EXIF označte viditelný skok ručně.
- **Úseky a střihy.** Označte záměrnou změnu světla a místa, kde se měření nemá přenášet mezi záběry. Sledujte upozornění na přepaly i nejisté snímky.

## Chybějící a poškozené snímky

Když fotoaparát snímek vynechal nebo fotku zkazil pták či světla auta, aplikace vytvoří nový ze sousedních. Klepněte pravým tlačítkem na snímek na časové ose a zvolte **Označit jako poškozený a vytvořit nový**, nebo **Vložit chybějící snímek za tento**. Na nečitelné fotky a mezery v časech pořízení vás upozorní krok Fotky. Originály se nemění a poškozený snímek můžete kdykoli vrátit.

Nejlépe to funguje u jednoho až tří snímků po sobě. Lodě, lidé a další věci, které se mezi fotkami posunou daleko, převezme aplikace celé z bližší fotky, takže se v tom místě na okamžik zastaví. Vytvořené snímky mají na ose modrý proužek.

## HDR

Pokud fotoaparát střídal expozice, TimeLapse navrhne skupiny po dvou až devíti snímcích. Zkontrolujte jejich pořadí a úplnost. Aplikace snímky zarovná a sloučí. V místech s pohybem použije referenční expozici. Volbou **Jen prostřední** použijete z každé série jen prostřední expozici, jako byste fotili jednou, a kdykoli se vrátit ke sloučení. Jednu skupinu můžete zpracovat i samostatně a uložit jako TIFF nebo JPG. Sloučení JPG je přibližné, protože fotoaparát už upravil tóny.

## Asistent

Asistent je volitelný. Vyberte Claude, ChatGPT nebo lokální AI. Při přihlášení ke Claude nebo ChatGPT otevře nástroj Claude Code nebo Codex oficiální přihlašovací stránku příslušné služby. Tam můžete zvolit Google. Oficiální nástroj musí být na Macu nainstalovaný a služba vyžaduje účet s příslušným předplatným. TimeLapse vaše heslo nikdy neuvidí.

Lokální AI běží přes Ollamu na tomto Macu bez účtu. Fotky zůstávají na Macu. Doporučený model je `gemma4:e4b` a má asi 9,5 GB. Mění jen základní posuvníky. Masky ani barevné tónování neupravuje.

U Claude a ChatGPT dostane vybraná služba vaše zadání, údaje o sekvenci a křivku jasu. Pokud souhlasíte, dostane také několik zmenšených náhledů bez metadat. Originály zůstávají na Macu. Návrh úprav si prohlédnete před potvrzením a export spouštíte ručně.

## Aktualizace a omezení

Aktualizace se hledají při spuštění a každých 24 hodin ve veřejných vydáních na GitHubu. U staženého balíčku aplikace ověří kontrolní součet, na macOS i verzi, identifikátor a podpis. Neuložená práce odloží restart.

Podpora RAW závisí na fotoaparátu a dekodéru macOS. Dostupná rozlišení a formáty videa závisejí na kodéru v Macu. HDR je určené pro slučování fotografií, video se exportuje v Rec.709. Aplikace neobsahuje vrstvy, titulky, hudbu ani zpomalování pomocí optického toku.

Na macOS v HEVC nebo ProRes můžete exportovat až do 8K. H.264 má limit 7680 × 4320. Pro 16K použijte ProRes. Zvětšení nepřidá detaily. Pro 16K se doporučuje 16 GB paměti. Snímek v 16K ProRes zabere podle poměru stran asi 60 až 75 MB.

Projekty s novými funkcemi nelze otevřít ve verzi 1.1. Projekty využívající jen funkce verze 1.1 v ní stále otevřete.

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
| K | Udělat z této fotky vzorovou nebo ji zrušit jako vzorovou |
| ⌘1 až ⌘5 | Přejít na krok |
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
