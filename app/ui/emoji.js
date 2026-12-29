// Made by scripts/emoji.py; don't change it by hand.
// Every emoji: the sign, its English name, then more English and German words to
// find it by. From Unicode Emoji 16.0 (https://unicode.org/Public/emoji/16.0/emoji-test.txt)
// and Unicode CLDR 48 (github.com/unicode-org/cldr, tag release-48), under the
// Unicode License v3 (SPDX: Unicode-3.0; https://www.unicode.org/license.txt):
//
// UNICODE LICENSE V3
//
// COPYRIGHT AND PERMISSION NOTICE
//
// Copyright © 1991-2026 Unicode, Inc.
//
// NOTICE TO USER: Carefully read the following legal agreement. BY
// DOWNLOADING, INSTALLING, COPYING OR OTHERWISE USING DATA FILES, AND/OR
// SOFTWARE, YOU UNEQUIVOCALLY ACCEPT, AND AGREE TO BE BOUND BY, ALL OF THE
// TERMS AND CONDITIONS OF THIS AGREEMENT. IF YOU DO NOT AGREE, DO NOT
// DOWNLOAD, INSTALL, COPY, DISTRIBUTE OR USE THE DATA FILES OR SOFTWARE.
//
// Permission is hereby granted, free of charge, to any person obtaining a
// copy of data files and any associated documentation (the "Data Files") or
// software and any associated documentation (the "Software") to deal in the
// Data Files or Software without restriction, including without limitation
// the rights to use, copy, modify, merge, publish, distribute, and/or sell
// copies of the Data Files or Software, and to permit persons to whom the
// Data Files or Software are furnished to do so, provided that either (a)
// this copyright and permission notice appear with all copies of the Data
// Files or Software, or (b) this copyright and permission notice appear in
// associated Documentation.
//
// THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY
// KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
// MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF
// THIRD PARTY RIGHTS.
//
// IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS NOTICE
// BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,
// OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS,
// WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION,
// ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA
// FILES OR SOFTWARE.
//
// Except as contained in this notice, the name of a copyright holder shall
// not be used in advertising or otherwise to promote the sale, use or other
// dealings in these Data Files or Software without prior written
// authorization of the copyright holder.
'use strict';

const EMOJI = [
  ['Smileys & Emotion', `
😀	grinning face	grinsendes gesicht cheerful cheery grin happy laugh nice smile smiling teeth froh fröhlich grinsen haha lachen lol lustig smiley
😃	grinning face with big eyes	grinsendes gesicht mit großen augen awesome grin happy mouth open smile smiling teeth yay fröhlich glücklich grinsen große lächeln lachen lol lustig mund offen smiley
😄	grinning face with smiling eyes	grinsendes gesicht mit lachenden augen eye grin happy laugh lol mouth open smile fröhlich geschlossen glücklich grinsen lächeln lachen lustig mund offen smiley witzig
😁	beaming face with smiling eyes	strahlendes gesicht mit lachenden augen eye grin grinning happy nice smile teeth fröhlich grinsen lächeln lachen lustig smiley strahlen zähne
😆	grinning squinting face	grinsegesicht mit zugekniffenen augen closed eyes haha hahaha happy laugh lol mouth open rofl smile smiling geschlossen gesicht grinsen hehe hihi lachen lustig mund offen smiley witzig zugekniffen zusammengekniffen
😅	grinning face with sweat	grinsendes gesicht mit schweißtropfen cold dejected excited mouth nervous open smile smiling stress stressed grinsen lächeln lachen lustig mund nervös offen schweiß schwitzen smiley
🤣	rolling on the floor laughing	sich vor lachen auf dem boden wälzen crying face funny haha happy hehe hilarious joy laugh lmao lol rofl roflmao tear gesicht lustig muahaha smiley tränen witzig
😂	face with tears of joy	gesicht mit freudentränen crying feels funny haha happy hehe hilarious laugh lmao lol rofl roflmao tear freude fröhlich hihi lachen lustig muahaha smiley tränen witzig
🙂	slightly smiling face	leicht lächelndes gesicht happy smile lächeln smiley
🙃	upside-down face	umgekehrtes gesicht hehe smile auf dem kopf lächeln smiley stehen umgekehrt
🫠	melting face	schmelzendes gesicht disappear dissolve embarrassed haha heat hot liquid lol melt sarcasm sarcastic auflösen beschämt flüssig hitze sarkasmus sarkastisch schmelzen schwitzen smiley verschwinden
😉	winking face	zwinkerndes gesicht flirt heartbreaker sexy slide tease wink winks auge flirten smiley zudrücken zugedrückt zukneifen zuzwinkern zwinkern
😊	smiling face with smiling eyes	lächelndes gesicht mit lachenden augen blush eye glad satisfied smile erröten freude freundlich glücklich lächeln lachen rot wangen
😇	smiling face with halo	lächelndes gesicht mit heiligenschein angel angelic angels blessed fairy fairytale fantasy happy innocent peaceful smile spirit tale brav engel glücklich lächeln lieb seelig smiley
🥰	smiling face with hearts	lächelndes gesicht mit herzen 3 adore crush heart ily love romance smile you anhimmeln bewundern hdgdl hdl herzchen lächeln lieb liebe smiley verknallt verliebt verzückt
😍	smiling face with heart-eyes	lächelndes gesicht mit herzförmigen augen 143 bae eye feels hearts ily kisses love romance romantic smile xoxo glücklich herzen herzförmig lächeln liebe smiley verliebt
🤩	star-struck	überwältigt excited eyes face grinning smile starry eyed wow aufgeregt augen gesicht grinsen smiley stern
😘	face blowing a kiss	kuss zuwerfendes gesicht adorbs bae flirt heart ily love lover miss muah romantic smooch xoxo you flirten küsschen küssen lieb smiley zuwerfen
😗	kissing face	küssendes gesicht 143 date dating flirt ily kiss love smooch smooches xoxo you flirten hdl knutsch kuss küssen smiley
☺️	smiling face	lächelndes gesicht happy outlined relaxed smile fröhlich lächeln rot smiley wangen
😚	kissing face with closed eyes	küssendes gesicht mit geschlossenen augen 143 bae blush date dating eye flirt ily kisses smooches xoxo geschlossen knutsch kuss küsschen küssen rot smiley ugen wangen
😙	kissing face with smiling eyes	küssendes gesicht mit lächelnden augen 143 closed date dating eye flirt ily kiss kisses love night smile flirten knutsch kuss küssen lächeln smiley
🥲	smiling face with tear	lachendes gesicht mit träne glad grateful happy joy pain proud relieved smile smiley touched berührt dankbar erleichtert freudenträne gerührt lächeln stolz
😋	face savoring food	sich die lippen leckendes gesicht delicious eat full hungry savor smile smiling tasty um yum yummy lächeln lecker leckeres essen leckender smiley zunge
😛	face with tongue	gesicht mit herausgestreckter zunge awesome cool nice party stuck out sweet ätsch bäh herausgestreckt lachen lustig smiley
😜	winking face with tongue	zwinkerndes gesicht mit herausgestreckter zunge crazy epic eye funny joke loopy nutty party stuck out wacky weirdo wink yolo auge herausgestreckt herausstrecken smiley zudrücken zugedrückt zwinkern
🤪	zany face	irres gesicht crazy eye eyes goofy large small auge augen groß irre klein smiley verrückt
😝	squinting face with tongue	gesicht mit herausgestreckter zunge und zusammengekniffenen augen closed eye eyes gross horrible omg stuck out taste whatever yolo auge bäh ekel herausgestreckt herausstrecken igitt schmeck schrecklich smiley zusammengekniffen zusammenkneifen
🤑	money-mouth face	gesicht mit dollarzeichen paid dollar geld mund smiley zunge
🤗	smiling face with open hands	gesicht mit umarmenden händen hug hugging drücken hände smiley umarmen umarmung
🤭	face with hand over mouth	verlegen kicherndes gesicht giggle giggling oops realization secret shock sudden surprise whoops haha hihi huch kichern lachen mund rot smiley wangen
🫢	face with open eyes and hand over mouth	gesicht mit offenen augen und über dem mund amazement awe disbelief embarrass gasp omg quiet scared shock surprise erschrecken erstaunen furcht geschockt offen schock smiley überraschung unglauben verlegenheit
🫣	face with peeking eye	gesicht mit durch die finger linsendem auge captivated embarrass hide hiding peek peep scared shy stare gebannt hervorlugen linsen schüchtern smiley spähen starren verlegen
🤫	shushing face	ermahnendes gesicht quiet shh shush ermahnen finger leise psst pst ruhe ruhig sch smiley
🤔	thinking face	nachdenkendes gesicht chin consider hmm ponder pondering wondering fragen grübeln hm komisch nachdenken nachdenklich smiley wundern
🫡	saluting face	salutierendes gesicht good luck ma am ok respect salute sir troops yes aye jawohl jawoll militär respekt salutieren smiley zu befehl
🤐	zipper-mouth face	gesicht mit reißverschlussmund keep quiet secret shut zip geheimnis halten mund reißverschluss schweigen smiley wahren
🤨	face with raised eyebrow	gesicht mit hochgezogenen augenbrauen disapproval disbelief distrust emoji hmm mild skeptic skeptical skepticism surprise what argwöhnisch hochgezogen misstrauen skeptisch smiley stutzig zweifel
😐	neutral face	neutrales gesicht awkward blank deadpan expressionless fine jealous meh oh shade straight unamused unhappy unimpressed whatever ausdruckslos kommentarlos smiley todernst unbeeindruckt
😑	expressionless face	ausdrucksloses gesicht awkward dead fine inexpressive jealous meh not oh omg straight uh unhappy unimpressed whatever ausdruckslos kommentarlos selbstgefällig smiley unbeeindruckt unglaublich
😶	face without mouth	gesicht ohne mund awkward blank expressionless mouthless mute quiet secret silence silent speechless kein smiley sprachlos
🫥	dotted line face	gestricheltes gesicht depressed disappear hidden hide introvert invisible meh whatever wtv depressiv deprimiert egal gestrichelt introvertiert smiley traurig unsichtbar verschwinden verstecken
😶‍🌫️	face in clouds	gesicht wolken absentminded fog head geistesabwesend im nebel kopf
😏	smirking face	süffisant lächelndes gesicht boss dapper flirt homie kidding leer shade slick sly smirk smug snicker suave suspicious swag feixen flirten lächeln mundwinkel schief smiley
😒	unamused face	verstimmtes gesicht bored fine jealous jel jelly pissed smh ugh uhh unhappy weird whatever langweilig smiley traurig unglücklich unzufrieden verstimmt
🙄	face with rolling eyes	augen verdrehendes gesicht eyeroll shade ugh whatever genervt meinetwegen nerv ohje rollen smiley verdrehen verrollen
😬	grimacing face	grimassen schneidendes gesicht awk awkward dentist grimace grinning smile smiling grimasse peinlich schneiden smiley verziehen zähne
😮‍💨	face exhaling	gesicht das ausatmet blow blowing exhale exhausted gasp groan relief sigh smiley smoke whisper whistle ausatmen erleichtert erschöpft husten puh pusten schnaufen seufz seufzen
🤥	lying face	lügendes gesicht liar lie pinocchio lüge nase schwindel
🫨	shaking face	zitterndes doppelgesicht crazy daze earthquake omg panic shock surprise vibrate whoa wow erdbeben gesicht panik schock smiley überrascht verrückt vibrieren zittern
🙂‍↔️	head shaking horizontally	kopfschütteln no shake nein schütteln
🙂‍↕️	head shaking vertically	kopfnicken nod yes ja nicken
😌	relieved face	erleichtertes gesicht calm peace relief zen augen entspannt erleichtert geschlossen smiley zufrieden
😔	pensive face	nachdenkliches gesicht awful bored dejected died disappointed losing lost sad sucks enttäuscht nachdenklich schrecklich smiley traurig verlieren verloren
😪	sleepy face	schläfriges gesicht crying good night sad sleep sleeping tired gute müde nacht schläfrig smiley traurig
🤤	drooling face	sabberndes gesicht sabbern smiley
😴	sleeping face	schlafendes gesicht bed bedtime good goodnight nap night sleep tired whatever yawn zzz dösen einschlafen gähnen gute nacht langweilig mittagsschlaf müde nickerchen schlaf schlafen smiley
🫩	face with bags under eyes	gesicht mit augenringen bored exhausted fatigued late sleepy tired weary augenringe erschöpft müde schläfrig smiley übermüdet
😷	face with medical mask	gesicht mit atemschutzmaske cold dentist dermatologist doctor dr germs medicine sick arzt bazillen erkältet krank krankheit mund mundschutz schutzmaske smiley viren virus
🤒	face with thermometer	gesicht mit fieberthermometer ill sick fieber krank messen smiley
🤕	face with head-bandage	gesicht mit kopfverband hurt injury ouch aua autsch kopf schmerzen smiley verband verletzung
🤢	nauseated face	würgendes gesicht gross nasty sick vomit ekel eklig erbrechen grün igitt smiley übelkeit übergeben widerlich würgen
🤮	face vomiting	kotzendes gesicht barf ew gross puke sick spew throw up vomit brechen erbrechen kotzen krank schlecht smiley speien spucken übel übergeben
🤧	sneezing face	niesendes gesicht fever flu gesundheit sick sneeze erkältet erkältung grippe hatschi krank nase niesen putzen smiley taschentuch
🥵	hot face	schwitzendes gesicht dying feverish heat panting red faced stroke sweating tongue erhitzt fieber fiebrig heiß herausstrecken hitze hitzschlag rot schnaufen schwitzen smiley zunge
🥶	cold face	frierendes gesicht blue faced freezing frostbite icicles subzero teeth bibbern blau eisig erfrieren frieren frösteln frostig kalt smiley unter null zähne zähneklappern zittern
🥴	woozy face	schwindeliges gesicht dizzy drunk eyes intoxicated mouth tipsy uneven wavy angeheitert angeschwipst angetrunken benebelt berauscht beschwipst betrunken gewellt mund schwindelig schwindlig smiley
😵	face with crossed-out eyes	benommenes gesicht dead dizzy feels knocked sick tired augen benommen ko krank kreuze schwindelig schwindlig smiley
😵‍💫	face with spiral eyes	gesicht mit spiralen als augen confused dizzy hypnotized omg smiley trouble whoa woah woozy höhenangst hypnose hypnotisiert schwindelig schwindlig verwirrt wirr
🤯	exploding head	explodierender kopf blown explode mind mindblown no shocked way entsetzt explodieren geschockt gesicht schock schockiert smiley überwältigt unglaublich
🤠	cowboy hat face	gesicht mit cowboyhut cowgirl hut smiley
🥳	partying face	partygesicht bday birthday celebrate celebration excited happy hat hooray horn party aufgeregt feier fest fröhlich geburtstag gesicht glückwunsch hurra hut smiley überraschung
🥸	disguised face	verkleidet disguise eyebrow glasses incognito moustache mustache nose person spy tache tash brille gesicht inkognito maske nase nasenbrille smiley spionieren verdeckt verkleidung
😎	smiling face with sunglasses	lächelndes gesicht mit sonnenbrille awesome beach bright bro chilling cool rad relaxed shades slay smile style swag win lächeln smiley
🤓	nerd face	strebergesicht brainy clever expert geek gifted glasses intelligent smart brille gesicht klug schlau schlaumeier smiley streber
🧐	face with monocle	gesicht mit monokel classy fancy rich stuffy wealthy elegant reich smiley
😕	confused face	verwundertes gesicht befuddled confusing dunno frown hm meh not sad sorry sure keine ahnung smiley traurig verwirrt verwundert weiß nicht
🫤	face with diagonal mouth	gesicht mit schrägem mund confused confusion disappointed doubt doubtful frustrated frustration meh skeptical unsure whatever wtv enttäuscht genervt hmpf keine ahnung langweilig skeptisch smiley unsicher zweifelnd
😟	worried face	besorgtes gesicht anxious butterflies nerves nervous sad stress stressed surprised worry besorgt smiley sorgen traurig
🙁	slightly frowning face	betrübtes gesicht frown sad betrübt schade smiley traurig
☹️	frowning face	düsteres gesicht frown sad deprimiert düster smiley stirnrunzelnd traurig
😮	face with open mouth	gesicht mit offenem mund believe forgot omg shocked surprised sympathy unbelievable unreal whoa wow you erstaunt offen schockiert unglaublich vergessen
😯	hushed face	verdutztes gesicht epic omg stunned surprised whoa woah erstaunt smiley sprachlos verdutzt
😲	astonished face	erstauntes gesicht cost no omg shocked totally way erstaunt nee schockiert smiley verwundert
😳	flushed face	errötetes gesicht mit großen augen amazed awkward crazy dazed dead disbelief embarrassed geez heat hot impressed jeez what wow erröten groß peinlich rot scham schämen smiley überrascht verlegen wangen
🥺	pleading face	bettelndes gesicht begging big eyes mercy not please pretty puppy sad why anflehen augen betteln bettelnd bitte bitten flehend groß kulleraugen smiley traurig welpenaugen
🥹	face holding back tears	gesicht das tränen zurückhält admiration aww cry embarrassed feelings grateful gratitude joy please proud resist sad aufgebracht dankbar freude freudentränen gerührt rührung smiley stolz weinen zurückhalten
😦	frowning face with open mouth	entsetztes gesicht caught frown guard scared scary surprise what wow entsetzt mund offen schockiert smiley verwundert
😧	anguished face	qualvolles gesicht forgot scared scary stressed surprise unhappy what wow arm leidend qualvoll smiley vergessen
😨	fearful face	ängstliches gesicht afraid anxious blame fear scared worried angst ängstlich besorgt
😰	anxious face with sweat	besorgtes gesicht mit schweißtropfen blue cold eek mouth nervous open rushed scared yikes angst ängstlich angstschweiß besorgt mund nervös offen schweiß
😥	sad but relieved face	trauriges aber erleichtertes gesicht anxious call close complicated disappointed not sweat time whew ängstlich enttäuscht erleichtert knapp schweiß traurig
😢	crying face	weinendes gesicht awful cry feels miss sad tear triste unhappy smiley träne traurig weinen
😭	loudly crying face	heulendes gesicht bawling cry sad sob tear tears unhappy flennen heulen schluchzen smiley tränen tränenfluss traurig weinen
😱	face screaming in fear	vor angst schreiendes gesicht epic fearful munch scared scream screamer shocked surprised woah ängstlich omg panik schrei schreien schreiend
😖	confounded face	verwirrtes gesicht annoyed confused cringe distraught feels frustrated mad sad bestürzt frustriert konfus smiley verwirrt verzweifelt
😣	persevering face	entschlossenes gesicht concentrate concentration focus headache persevere ausdauernd durchhalten fokus konzentration konzentrieren kopfschmerzen
😞	disappointed face	enttäuschtes gesicht awful blame dejected fail losing sad unhappy enttäuscht leider schade smiley traurig verloren
😓	downcast face with sweat	bedrücktes gesicht mit schweiß close cold feels headache nervous sad scared yikes angstschweiß augen bedrückt geschlossen kopfschmerzen smiley
😩	weary face	erschöpftes gesicht crying fail feels hungry mad nooo sad sleepy tired unhappy erschöpft fehlschlag hungrig müde nein smiley unglücklich
😫	tired face	müdes gesicht cost feels nap sad sneeze müde niesen smiley traurig
🥱	yawning face	gähnendes gesicht bedtime bored goodnight nap night sleep sleepy tired whatever yawn zzz gähnen gähnend gelangweilt langweilig müde öde schnarch smiley
😤	face with steam from nose	schnaubendes gesicht anger angry feels fume fuming furious fury mad triumph unhappy won erleichtert gewonnen
😡	enraged face	schmollendes gesicht anger angry feels mad maddening pouting rage red shade unhappy upset rot angelaufener smiley wütend
😠	angry face	verärgertes gesicht anger blame feels frustrated mad maddening rage shade unhappy upset ärgern böse smiley verärgert wut wütend zornig
🤬	face with symbols on mouth	gesicht mit symbolen über dem mund censor cursing cussing mad pissed swearing ärger ärgern fluchen schimpfen schimpfwort smiley symbole verdammt wut wütend zensur
😈	smiling face with horns	grinsendes gesicht mit hörnern demon devil evil fairy fairytale fantasy purple shade smile tale böse dämon dämonin fantasie grinsen hörner lila märchen satan smiley teufel violett
👿	angry face with horns	wütendes gesicht mit hörnern demon devil evil fairy fairytale fantasy imp mischievous purple shade tale böse dämon dämonin fantasie hörner kobold lila märchen satan teufel teufelchen violett wütend
💀	skull	totenkopf body dead death face fairy fairytale i m lmao monster tale yolo gesicht knochen märchen schädel tod tot
☠️	skull and crossbones	totenkopf mit gekreuzten knochen bone dead death face monster gekreuzt gesicht piratenflagge schädel tod tot
💩	pile of poo	kothaufen bs comic doo dung face fml monster poop smelly smh stink stinks stinky turd kot mist
🤡	clown face	gesicht
👹	ogre	ungeheuer creature devil face fairy fairytale fantasy mask monster scary tale gesicht gruselig japan japanisch märchen maske oger
👺	goblin	kobold angry creature face fairy fairytale fantasy mask mean monster tale gemein gesicht japan japanisch märchen maske tengu ungeheuer wütend
👻	ghost	gespenst boo creature excited face fairy fairytale fantasy halloween haunting monster scary silly tale buh geist gesicht gruselig märchen spuk zunge
👽	alien	außerirdischer creature extraterrestrial face fairy fairytale fantasy monster space tale ufo all außerirdisch außerirdische gesicht märchen weltraum wesen
👾	alien monster	computerspiel creature extraterrestrial face fairy fairytale fantasy game gamer games pixelated space tale ufo gesicht
🤖	robot	roboter face monster gesicht robotergesicht roboterkopf
😺	grinning cat	grinsende katze animal face mouth open smile smiling gesicht grinsen katzengesicht lachen lol lustig mund offen smiley tier
😸	grinning cat with smiling eyes	grinsende katze mit lachenden augen animal eye face grin smile gesicht grinsen katzengesicht lachen smiley tier
😹	cat with tears of joy	katze mit freudentränen animal face laugh laughing lol tear freude gesicht katzengesicht lachen smiley tier tränen
😻	smiling cat with heart-eyes	lachende katze mit herzen als augen animal eye face love smile gesicht herzaugen katzengesicht lächeln lachen liebe smiley tier verliebt
😼	cat with wry smile	verwegen lächelnde katze animal face ironic gesicht grinsen ironisch katzengesicht lächeln lachen smiley tier
😽	kissing cat	küssende katze animal closed eye eyes face kiss augen geschlossen gesicht katzengesicht kuss küsschen küsse küssen rot smiley tier wangen
🙀	weary cat	erschöpfte katze animal face oh surprised angst erschöpft gesicht katzengesicht panik schock schockiert schrei schreien smiley tier überrascht
😿	crying cat	weinende katze animal cry face sad tear gesicht katzengesicht smiley tier träne traurig weinen
😾	pouting cat	schmollende katze animal face gesicht katzengesicht schmollen schmollmund smiley tier verärgert
🙈	see-no-evil monkey	sich die augen zuhaltendes affengesicht embarrassed face forbidden forgot gesture hide omg prohibited scared secret smh watch affe böse geheimnis gemein geste nein sehen tier verboten vergessen verstecken zuhalten
🙉	hear-no-evil monkey	sich die ohren zuhaltendes affengesicht animal ears face forbidden gesture listen not prohibited secret shh tmi affe böse geheimnis gemein geste hören nein tier verboten zuhalten zuhören
🙊	speak-no-evil monkey	sich den mund zuhaltendes affengesicht animal face forbidden gesture not oops prohibited quiet secret stealth affe böse geheimnis gemein geste hand heimlich leise nein sagen sprechen still tier ups verboten zuhalten
💌	love letter	liebesbrief heart mail romance valentine brief herz liebe post siegel
💘	heart with arrow	herz mit pfeil 143 adorbs cupid date emotion ily love romance valentine liebe
💝	heart with ribbon	herz mit schleife 143 anniversary emotion ily kisses valentine xoxo hochzeitstag jahrestag küsschen küsse liebe valentinstag
💖	sparkling heart	funkelndes herz 143 emotion excited good ily kisses morning night sparkle xoxo aufregung funkeln gefühl glitzern liebe morgen nacht rosa
💗	growing heart	wachsendes herz 143 emotion excited heartpulse ily kisses muah nervous pulse xoxo aufregung gefühl herzschlag küsschen küsse liebe nervös nervosität puls wachsen
💓	beating heart	schlagendes herz 143 cardio emotion heartbeat ily love pulsating pulse gefühl herzschlag liebe puls pulsieren schlagen
💞	revolving hearts	kreisende herzen 143 adorbs anniversary emotion heart gefühl herz hochzeitstag jahrestag kreisen liebe süß
💕	two hearts	zwei herzen 143 anniversary date dating emotion heart ily kisses love loving xoxo gefühl herz hochzeitstag jahrestag küsschen küsse liebe rendezvous
💟	heart decoration	herzdekoration 143 emotion hearth purple white deko gefühl herz liebe lila violett weiß
❣️	heart exclamation	herz als ausrufezeichen heavy mark punctuation satzzeichen
💔	broken heart	gebrochenes herz break crushed emotion heartbroken lonely sad allein gebrochen gefühl herzschmerz liebeskummer schmerz traurig trennung zerbrochen
❤️‍🔥	heart on fire	herz in flammen burn love lust sacred brennendes leidenschaft liebe
❤️‍🩹	mending heart	herz mit verband healthier improving recovering recuperating well besserung genesen
❤️	red heart	rotes herz emotion love
🩷	pink heart	pinkes herz 143 adorable cute emotion ily like love special sweet gefallen gefällt gefühl liebe mag mögen niedlich rosa süß verliebt
🧡	orange heart	oranges herz 143 liebe
💛	yellow heart	gelbes herz 143 cardiac emotion ily love gefühl gelb herzlich liebe
💚	green heart	grünes herz 143 emotion ily love romantic gefühl grün liebe romantisch
💙	blue heart	blaues herz 143 emotion ily love romance blau gefühl liebe romantisch
🩵	light blue heart	hellblaues herz 143 cute cyan emotion ily like love sky special teal aquamarin gefallen gefällt gefühl hdl hellblau liebe mag mögen niedlich süß türkis zyan
💜	purple heart	lila herz 143 bestest emotion ily love beste gefühl hdl liebe lilafarben violett
🤎	brown heart	braunes herz 143 braun
🖤	black heart	schwarzes herz evil wicked böse schwarz
🩶	grey heart	graues herz 143 emotion gray ily love silver slate special grau hdl liebe schieferfarben silber silberfarben
🤍	white heart	weißes herz 143 weiß
💋	kiss mark	kussabdruck dating emotion heart kissing lips romance sexy gefühl knutsch kuss küssen liebe lippen lippenstift romantisch
💯	hundred points	100 punkte a agree clearly definitely faithful fleek full keep perfect point score true truth yup punktestand volle punktzahl
💢	anger symbol	ärger angry comic mad upset wut
💥	collision	zusammenstoß bomb boom collide comic explode bombe explodieren explosion kollidieren kollision zusammenstoßen
💫	dizzy	schwindlig comic shining shooting star stars benommen benommenheit komet stern sterne sternschnuppe
💦	sweat droplets	schweißtropfen comic drip droplet drops splashing squirt water wet work workout feucht nass schweiß schwitzen trainieren training tropfen wasser
💨	dashing away	staubwolke cloud comic dash fart fast go gone gotta running smoke rennen weglaufen
🕳️	hole	loch schwarz
💬	speech balloon	sprechblase mit drei punkten bubble comic dialog message sms talk text typing gespräch unterhaltung
👁️‍🗨️	eye in speech bubble	auge sprechblase balloon witness dialog reden sprechen zeuge
🗨️	left speech bubble	sprechblase links balloon dialog reden sprechen unterhaltung
🗯️	right anger bubble	sprechblase für wütende aussage rechts angry balloon mad wütend
💭	thought balloon	gedankenblase bubble cartoon cloud comic daydream decisions dream idea invent invention realize think thoughts wonder nachdenken
💤	ZZZ	schlafen comic good goodnight night sleep sleeping sleepy tired buchstaben gähn langweilig müde nickerchen öde schlaf schnarchen`],
  ['People & Body', `
👋	waving hand	winkende bye cya g2g greetings gtg hello hey hi later outtie ttfn ttyl wave yo you auf wiedersehen bis später ciao guten tag hallo tschüs tschüss winken
🤚	raised back of hand	erhobene von hinten backhand erhoben erhobener handrücken
🖐️	hand with fingers splayed	mit gespreizten fingern finger raised stop 5 fünf gespreizt
✋	raised hand	erhobene 5 five high stop erhoben halt handfläche schlag ein stopp warte
🖖	vulcan salute	vulkanischer gruß finger hand hands grüßen hände spreizen
🫱	rightwards hand	nach rechts weisende handshake hold reach right rightward shake ausgestreckt ausstrecken hände händeschütteln reichen schütteln weisen
🫲	leftwards hand	nach links weisende handshake hold left leftward reach shake ausgestreckt ausstrecken hände händeschütteln reichen schütteln weisen
🫳	palm down hand	mit handfläche nach unten dismiss drop dropped pick shoo up abweisen fallen lassen fallenlassen handgeste hau ab verscheuchen wegscheuchen wegschicken
🫴	palm up hand	mit handfläche nach oben beckon catch come hold know lift me offer tell anbieten angebot darbieten einladen entgegenstrecken handgeste kommen locken reichen
🫷	leftwards pushing hand	nach links schiebende block five halt high hold leftward pause push refuse slap stop wait drücken 5 moment nein schieben schluss stopp warte mal warten
🫸	rightwards pushing hand	nach rechts schiebende block five halt high hold pause push refuse rightward slap stop wait drücken 5 moment nein schieben schluss stopp warte mal warten
👌	OK hand	zeichen awesome bet dope fleek fosho got gotcha legit okay pinch rad sure sweet three exzellent finger genial in ordnung natürlich perfekt super
🤌	pinched fingers	zusammengedrückte finger gesture hand hold huh interrogation patience relax sarcastic ugh what zip bündelhand fingerspitzen gehts noch geste handgeste italienisch was zusammengedrückt zusammengelegt
🤏	pinching hand	wenig geste amount bit fingers little small sort betrag finger gering klein menge unbedeutend winzig
✌️	victory hand	geste peace v sieg
🤞	crossed fingers	hand mit gekreuzten fingern cross finger luck gekreuzt
🫰	hand with index finger and thumb crossed	mit gekreuztem zeigefinger und daumen 3 expensive heart love money snap fingerherz gekreuzt geld handgeste kosten teuer
🤟	love-you gesture	ich liebe dich geste fingers hand ily three drei finger hdl
🤘	sign of the horns	teufelsgruß finger hand rock on corna heavy hörner mano cornuta metal metalhand pommesgabel teufel yeah
🤙	call me hand	ruf mich an handzeichen hang loose shaka anruf anrufen
👈	backhand index pointing left	nach links weisender zeigefinger finger hand point handrückseite weisen zeigen
👉	backhand index pointing right	nach rechts weisender zeigefinger finger hand point handrückseite weisen zeigen
👆	backhand index pointing up	nach oben weisender zeigefinger von hinten finger hand point aufwärts handrücken handrückseite hier hinauf melden rauf weisen zeigen
🖕	middle finger	mittelfinger hand
👇	backhand index pointing down	nach unten weisender zeigefinger finger hand point abwärts handrücken handrückseite hinab hinunter runter weisen zeigen
☝️	index pointing up	nach oben weisender zeigefinger von vorne finger hand point this handvorderseite hier melden weisen zeigen
🫵	index pointing at the viewer	auf betrachter zeigender zeigefinger finger hand poke you deuten du fingerzeig handgeste sie stupsen zeigen
👍	thumbs up	daumen hoch 1 good hand like thumb yes einverstanden finger gut in ordnung jawohl klar klasse nach oben ok super top
👎	thumbs down	daumen runter 1 bad dislike good hand no nope thumb nach unten schlecht
✊	raised fist	erhobene faust clenched hand punch solidarity erhoben kampf solidarität
👊	oncoming fist	geballte faust absolutely agree boom bro bruh bump clenched correct hand knuckle pound punch rock ttyl absolut geballt korrekt zustimmen
🤛	left-facing fist	faust nach links leftwards hand
🤜	right-facing fist	faust nach rechts rightwards hand
👏	clapping hands	klatschende hände applause approval awesome clap congrats congratulations excited good great hand homie job nice prayed well yay applaudieren applaus beifall gratulation großartig gut klatschen klatschend toll
🙌	raising hands	zwei erhobene handflächen celebration gesture hand hooray praise raised erhoben feiern geste hände hurra
🫶	heart hands	hände die herz bilden 3 love you finger geste händeherz handgeste handherz hdl liebe
👐	open hands	offene hände hand hug jazz swerve offen umarmen umarmung
🤲	palms up together	handflächen nach oben cupped dua hands pray prayer wish beten gebet hand hände zusammen
🤝	handshake	handschlag agreement deal hand meeting shake hände händeschütteln vereinbarung
🙏	folded hands	zusammengelegte handflächen appreciate ask beg blessed bow cmon five gesture hand high please pray thanks thx beten betend bitten danke danken gebet gefaltet grüßen zusammengelegt
✍️	writing hand	schreibende write schreiben schreibend stift
💅	nail polish	nagellack bored care cosmetics done makeup manicure whatever kosmetik maniküre nagel nagelpflege
🤳	selfie	camera phone smartphone
💪	flexed biceps	angespannter bizeps arm beast bench bodybuilder bro curls flex gains gym jacked muscle press ripped strong weightlift fitnessstudio gewichtheben muckies muskeln stark training
🦾	mechanical arm	armprothese accessibility prosthetic barrierefreiheit prothese
🦿	mechanical leg	beinprothese accessibility prosthetic barrierefreiheit bein prothese
🦵	leg	bein bent foot kick knee limb extremität fuß gebeugtes knie gliedmaße körperglied körperteil treten tritt
🦶	foot	fuß ankle feet kick stomp füße knöchel körperteil stampfen treten tritt
👂	ear	ohr body ears hear hearing listen listening sound hören körperteil
🦻	ear with hearing aid	ohr mit hörgerät accessibility hard barrierefreiheit gehörlos hilfsgerät hörhilfe schwerhörig taub
👃	nose	nase body noses nosey odor smell smells körperteil riechen
🧠	brain	gehirn intelligent smart hirn intelligenz klug schlau
🫀	anatomical heart	herz organ beat cardiology heartbeat pulse real red anatomie herzschlag körper körperteil mensch puls schlagen
🫁	lungs	lunge breath breathe exhalation inhalation lung organ respiration atem atmen ausatmen einatmen körper körperteil lungenflügel mensch
🦷	tooth	zahn dentist pearly teeth white perlweiß weiß zahnarzt zahnärztin zähne
🦴	bone	knochen bones dog skeleton wishbone hund hundeknochen kauknochen skelett
👀	eyes	augen body eye face googly look looking omg peep see seeing auge gesicht gucken schauen sehen
👁️	eye	auge 1 body one blick körper körperteil schauen sehen
👅	tongue	zunge body lick slurp ätsch hmm körperteil lecken lecker mmh
👄	mouth	mund beauty body kiss kissing lips lipstick körperteil kuss lippen lippenstift
🫦	biting lip	auf lippe beißen anxious bite fear flirt flirting kiss lipstick nervous sexy uncomfortable worried worry angst ängstlich besorgt flirten flirtend kuss lippenstift mund nervös unbehaglich zähne
👶	baby	babies children goo infant newborn pregnant young gesicht jung kind kleinkind locke
🧒	child	kind bright eyed grandchild kid young younger enkelkind jung jünger munter strahlend
👦	boy	junge bright eyed child grandson kid son young younger enkelsohn gesicht jung jünger kind munter sohn strahlend
👧	girl	mädchen bright eyed child daughter granddaughter kid virgo young younger zodiac enkeltochter gesicht jung jünger kind munter strahlend tochter
🧑	person	adult erwachsen erwachsene mensch
👱	person: blond hair	blondes haar haired human blondhaarig gesicht mensch
👨	man	mann adult bro erwachsen gesicht
🧔	person: beard	bart bearded whiskers bärtig schnurrbart
🧔‍♂️	man: beard	mann bart bearded whiskers mit
🧔‍♀️	woman: beard	frau bart bearded whiskers mit
👨‍🦰	man: red hair	mann rotes haar adult bro erwachsen gesicht
👨‍🦱	man: curly hair	mann lockiges haar adult bro erwachsen gesicht
👨‍🦳	man: white hair	mann weißes haar adult bro erwachsen gesicht
👨‍🦲	man: bald	mann glatze adult bro erwachsen gesicht
👩	woman	frau adult lady erwachsen gesicht
👩‍🦰	woman: red hair	frau rotes haar adult lady erwachsen gesicht
🧑‍🦰	person: red hair	rotes haar adult erwachsen erwachsene mensch
👩‍🦱	woman: curly hair	frau lockiges haar adult lady erwachsen gesicht
🧑‍🦱	person: curly hair	lockiges haar adult erwachsen erwachsene mensch
👩‍🦳	woman: white hair	frau weißes haar adult lady erwachsen gesicht
🧑‍🦳	person: white hair	weißes haar adult erwachsen erwachsene mensch
👩‍🦲	woman: bald	frau glatze adult lady erwachsen gesicht
🧑‍🦲	person: bald	glatze adult erwachsen erwachsene mensch
👱‍♀️	woman: blond hair	frau haired blonde gesicht haar
👱‍♂️	man: blond hair	mann haired blonder gesicht haar
🧓	older person	ältere adult elderly grandparent old wise alt älter erwachsen großeltern mensch weise
👴	old man	älterer mann adult bald elderly gramps grandfather grandpa wise alt älter erwachsen großeltern großvater mensch opa senior weise
👵	old woman	ältere frau adult elderly grandma grandmother granny lady wise alt älter erwachsen großeltern großmutter mensch oma seniorin weise
🙍	person frowning	missmutige annoyed disappointed disgruntled disturbed frown frustrated gesture irritated upset frustriert gesicht missmutig runzeln stirnrunzelnd unzufrieden verärgert
🙍‍♂️	man frowning	missmutiger mann annoyed disappointed disgruntled disturbed frown frustrated gesture irritated upset frustriert gesicht missmutig runzeln stirnrunzelnd unzufrieden verärgert
🙍‍♀️	woman frowning	missmutige frau annoyed disappointed disgruntled disturbed frown frustrated gesture irritated upset frustriert gesicht missmutig runzeln stirnrunzelnd unzufrieden verärgert
🙎	person pouting	schmollende disappointed downtrodden frown grimace scowl sulk upset whine eingeschnappt enttäuscht jammerd jammern schmollen schmollend verärgert
🙎‍♂️	man pouting	schmollender mann disappointed downtrodden frown grimace scowl sulk upset whine eingeschnappt enttäuscht jammerd jammern schmollen schmollend verärgert
🙎‍♀️	woman pouting	schmollende frau disappointed downtrodden frown grimace scowl sulk upset whine eingeschnappt enttäuscht jammerd jammern schmollen schmollend verärgert
🙅	person gesturing NO	mit überkreuzten armen forbidden gesture hand not prohibit arme gesicht nein nicht überkreuzt verbieten verboten
🙅‍♂️	man gesturing NO	mann mit überkreuzten armen forbidden gesture hand not prohibit arme gesicht nein nicht überkreuzt verbieten verboten
🙅‍♀️	woman gesturing NO	frau mit überkreuzten armen forbidden gesture hand not prohibit arme gesicht
🙆	person gesturing OK	mit händen auf dem kopf exercise gesture hand omg geste hände oje über übung
🙆‍♂️	man gesturing OK	mann mit händen auf dem kopf exercise gesture hand omg geste hände oje über übung
🙆‍♀️	woman gesturing OK	frau mit händen auf dem kopf exercise gesture hand omg geste hände oje über übung
💁	person tipping hand	infoschalter mitarbeiter in fetch flick flip gossip sarcasm sarcastic sassy seriously whatever abgekippt beleidigen gerüchte geste klatsch klatschen sarkasmus sarkastisch tratsch tratschen
💁‍♂️	man tipping hand	infoschalter mitarbeiter fetch flick flip gossip sarcasm sarcastic sassy seriously whatever abgekippt beleidigen gerüchte geste klatsch klatschen mann sarkasmus sarkastisch tratsch tratschen
💁‍♀️	woman tipping hand	infoschalter mitarbeiterin fetch flick flip gossip sarcasm sarcastic sassy seriously whatever auskunft frau informationen
🙋	person raising hand	mit erhobenem arm gesture here know me pick question raise aufzeigen drankommen drannehmen frage geste heben hier ich sich melden wissen
🙋‍♂️	man raising hand	mann mit erhobenem arm gesture here know me pick question raise aufzeigen drankommen drannehmen frage geste heben hier ich sich melden wissen
🙋‍♀️	woman raising hand	frau mit erhobenem arm gesture here know me pick question raise aufzeigen drankommen drannehmen frage geste heben hier ich sich melden wissen
🧏	deaf person	gehörlose accessibility ear gesture hear barrierefreiheit gehörlos hören ohr schwerhörig taub
🧏‍♂️	deaf man	gehörloser mann accessibility ear gesture hear gehörlos taub
🧏‍♀️	deaf woman	gehörlose frau accessibility ear gesture hear gehörlos taub
🙇	person bowing	sich verbeugende apology ask beg bow favor forgive gesture meditate meditation pity regret sorry bedauern bitten demut entschuldigung geste kniefall meditieren unterwerfen verbeugen verzeihung
🙇‍♂️	man bowing	sich verbeugender mann apology ask beg bow favor forgive gesture meditate meditation pity regret sorry demut verbeugen
🙇‍♀️	woman bowing	sich verbeugende frau apology ask beg bow favor forgive gesture meditate meditation pity regret sorry bedauern bitten demut entschuldigung geste kniefall meditieren unterwerfen verbeugen verzeihung
🤦	person facepalming	sich an den kopf fassende again bewilder disbelief exasperation facepalm no not oh omg shock smh fassen frustriert genervt gesicht nein unfassbar unglaublich verzweifelt
🤦‍♂️	man facepalming	sich an den kopf fassender mann again bewilder disbelief exasperation facepalm no not oh omg shock smh fassen frustriert genervt gesicht nein unfassbar unglaublich verzweifelt
🤦‍♀️	woman facepalming	sich an den kopf fassende frau again bewilder disbelief exasperation facepalm no not oh omg shock smh fassen frustriert genervt gesicht nein unfassbar unglaublich verzweifelt
🤷	person shrugging	schulterzuckende doubt dunno guess idk ignorance indifference knows maybe shrug whatever who egal gleichgültig keine ahnung schultern zucken schulterzuckend weiß nicht zweifel
🤷‍♂️	man shrugging	schulterzuckender mann doubt dunno guess idk ignorance indifference knows maybe shrug whatever who egal gleichgültig keine ahnung schultern zucken schulterzuckend weiß nicht zweifel
🤷‍♀️	woman shrugging	schulterzuckende frau doubt dunno guess idk ignorance indifference knows maybe shrug whatever who egal gleichgültig keine ahnung schultern zucken schulterzuckend weiß nicht zweifel
🧑‍⚕️	health worker	arzt ärztin doctor healthcare nurse therapist arztkittel doktor in
👨‍⚕️	man health worker	arzt doctor healthcare nurse therapist arztkittel doktor krankenpfleger pfleger
👩‍⚕️	woman health worker	ärztin doctor healthcare nurse therapist arztkittel doktor krankenschwester pflegerin
🧑‍🎓	student	in graduate absolvent doktorhut uni
👨‍🎓	man student	graduate absolvent diplom doktorhut uni
👩‍🎓	woman student	studentin graduate abschluss absolventin diplom doktorhut uni
🧑‍🏫	teacher	lehrer in instructor lecturer professor dozent
👨‍🏫	man teacher	lehrer instructor lecturer professor dozent mann tafel
👩‍🏫	woman teacher	lehrerin instructor lecturer professor dozentin frau professorin
🧑‍⚖️	judge	richter in justice law scales waage
👨‍⚖️	man judge	richter justice law scales gerechtigkeit mann recht
👩‍⚖️	woman judge	richterin justice law scales frau gerechtigkeit recht
🧑‍🌾	farmer	bauer bäuerin gardener rancher in gärtner landwirt
👨‍🌾	man farmer	bauer gardener rancher ähre gärtner landwirt
👩‍🌾	woman farmer	bäuerin gardener rancher ähre farmerin gärtnerin landwirtin
🧑‍🍳	cook	koch köchin chef kochen
👨‍🍳	man cook	koch chef kochen restaurant
👩‍🍳	woman cook	köchin chef kochen
🧑‍🔧	mechanic	mechaniker in electrician plumber tradesperson elektriker klempner
👨‍🔧	man mechanic	mechaniker electrician plumber tradesperson elektriker handwerker klempner mann
👩‍🔧	woman mechanic	mechanikerin electrician plumber tradesperson elektrikerin frau handwerkerin klempnerin
🧑‍🏭	factory worker	fabrikarbeiter in assembly industrial arbeiter fabrik industriell montage
👨‍🏭	man factory worker	fabrikarbeiter assembly industrial fabrik helm
👩‍🏭	woman factory worker	fabrikarbeiterin assembly industrial fabrik frau helm
🧑‍💼	office worker	büroangestellte r architect business manager white collar architekt in schlips und kragen
👨‍💼	man office worker	büroangestellter architect business manager white collar angestellter büro mann
👩‍💼	woman office worker	büroangestellte architect business manager white collar angestellte büro frau managerin mangerin
🧑‍🔬	scientist	wissenschaftler in biologist chemist engineer mathematician physicist forscher labor
👨‍🔬	man scientist	wissenschaftler biologist chemist engineer mathematician physicist chemie forscher labor
👩‍🔬	woman scientist	wissenschaftlerin biologist chemist engineer mathematician physicist forscherin frau labor
🧑‍💻	technologist	it experte it expertin coder computer developer inventor software bildschirm entwickler in
👨‍💻	man technologist	it experte coder computer developer inventor software arbeit bildschirm büro entwickler mann office
👩‍💻	woman technologist	it expertin coder computer developer inventor software arbeit bildschirm büro entwickler entwicklerin frau laptop office
🧑‍🎤	singer	sänger in actor entertainer rock rockstar star
👨‍🎤	man singer	sänger actor entertainer rock rockstar star mann mikrofon popstar schauspieler
👩‍🎤	woman singer	sängerin actor entertainer rock rockstar star frau mikrofon popstar schauspielerin
🧑‍🎨	artist	künstler in palette farbpalette maler
👨‍🎨	man artist	künstler palette farbpalette maler mann
👩‍🎨	woman artist	künstlerin palette farbpalette frau malerin
🧑‍✈️	pilot	in plane flugzeug
👨‍✈️	man pilot	plane flugzeug mann
👩‍✈️	woman pilot	pilotin plane flieger flugzeug frau
🧑‍🚀	astronaut	in rocket space raumfahrt weltraum
👨‍🚀	man astronaut	rocket space mann raumfahrt weltraum
👩‍🚀	woman astronaut	astronautin rocket space frau raumfahrt weltraum
🧑‍🚒	firefighter	feuerwehrmann frau fire firetruck feuerwehrhelm
👨‍🚒	man firefighter	feuerwehrmann fire firetruck feuerwehr feuerwehrhelm mann
👩‍🚒	woman firefighter	feuerwehrfrau fire firetruck feuerwehrhelm frau
👮	police officer	polizist in apprehend arrest citation cop law over pulled undercover beruf festnehmen gesetzeshüter gesicht person polizei polizistin uniform verhaften
👮‍♂️	man police officer	polizist apprehend arrest citation cop law over pulled undercover mann polizei
👮‍♀️	woman police officer	polizistin apprehend arrest citation cop law over pulled undercover beruf festnehmen frau gesetzeshüterin person polizei uniform verhaften
🕵️	detective	detektiv in sleuth spy lupe sherlock spion
🕵️‍♂️	man detective	detektiv sleuth spy mann spion
🕵️‍♀️	woman detective	detektivin sleuth spy frau spionage spionin
💂	guard	wache buckingham helmet london palace bärenfellmütze gesicht wachfrau wachmann wachsoldat wachsoldatin wächter
💂‍♂️	man guard	wachsoldat buckingham helmet london palace wache
💂‍♀️	woman guard	wachsoldatin buckingham helmet london palace helm palast wache wächter
🥷	ninja	assassin fight fighter hidden person secret skills sly soldier stealth war ausdauer geheimmission kämpfer killer krieger kunoichi mörder shinobi soldat vermummt
👷	construction worker	bauarbeiter in build fix hardhat hat man person rebuild remodel repair work arbeit bau bauarbeiterin beruf gesicht helm schutzhelm umbauen
👷‍♂️	man construction worker	bauarbeiter build fix hardhat hat rebuild remodel repair work baustelle helm
👷‍♀️	woman construction worker	bauarbeiterin build fix hardhat hat man rebuild remodel repair work bauarbeiter baustelle frau helm mann
🫅	person with crown	mit krone monarch noble regal royal royalty adelig könig königin königlich königliche hoheit krönung monarchin prinz prinzessin
🤴	prince	prinz crown fairy fairytale fantasy king royal royalty tale krone
👸	princess	prinzessin crown fairy fairytale fantasy queen royal royalty tale gesicht krone märchen
👳	person wearing turban	mit bart dreitagebart
👳‍♂️	man wearing turban	mann mit gesicht
👳‍♀️	woman wearing turban	frau mit gesicht
👲	person with skullcap	mann mit chinesischem hut cap chinese gua guapi hat mao pi china chinesisch gesicht kappe mütze
🧕	woman with headscarf	frau mit kopftuch bandana head hijab kerchief mantilla tichel hidschab person tuch
🤵	person in tuxedo	im smoking formal wedding anzug bräutigam formell mann vornehm
🤵‍♂️	man in tuxedo	mann im smoking formal groom wedding
🤵‍♀️	woman in tuxedo	frau im smoking formal wedding
👰	person with veil	mit schleier wedding braut gesicht hochzeit
👰‍♂️	man with veil	mann mit schleier wedding
👰‍♀️	woman with veil	frau mit schleier bride wedding
🤰	pregnant woman	schwangere frau schwanger
🫃	pregnant man	schwangerer mann belly bloated full overeat aufgebläht bauch dick person schwanger überfressen zu viel gegessen
🫄	pregnant person	schwangere belly bloated full overeat stuffed aufgebläht bauch dick dicker schwanger schwangerschaft überfressen zu viel gegessen
🤱	breast-feeding	stillen baby mom mother nursing woman brust frau person
👩‍🍼	woman feeding baby	frau die die flasche gibt feed mom mother nanny newborn nursing eltern geben gebende füttern mama milch mutter neugeborenes person säugling
👨‍🍼	man feeding baby	mann der die flasche gibt dad father feed nanny newborn nursing geben gebender füttern
🧑‍🍼	person feeding baby	die die flasche gibt feed nanny newborn nursing parent geben gebende
👼	baby angel	putte church face fairy fairytale fantasy tale engel gesicht kind märchen
🎅	Santa Claus	weihnachtsmann celebration christmas fairy fantasy father holiday merry tale xmas weihnachten
🤶	Mrs. Claus	weihnachtsfrau celebration christmas fairy fantasy holiday merry mother santa tale xmas weihnachten
🧑‍🎄	Mx Claus	weihnachtsperson celebration christmas fairy fantasy holiday merry santa tale xmas gesicht mit hut person weihnachten weihnachtsfrau weihnachtshut weihnachtsmann weihnachtsmütze
🦸	superhero	superheld in good hero superpower held person superheldin superkraft superkräfte superman übermensch umhang
🦸‍♂️	man superhero	superheld good hero superpower held
🦸‍♀️	woman superhero	heldin good hero heroine superpower superheldin
🦹	supervillain	bösewicht bad criminal evil superpower villain böse bösewichtin krimineller person schurke schurkin superkräfte superschurke superschurkin verbrecher
🦹‍♂️	man supervillain	männlicher bösewicht bad criminal evil superpower villain böse
🦹‍♀️	woman supervillain	weiblicher bösewicht bad criminal evil superpower villain böse
🧙	mage	magier in fantasy magic play sorcerer sorceress sorcery spell summon witch wizard hexe hexenmeister magiker person zauberer zauberin zaubern zauberspruch zauberstab
🧙‍♂️	man mage	magier fantasy magic play sorcerer sorceress sorcery spell summon witch wizard hexenmeister zauberer
🧙‍♀️	woman mage	magierin fantasy magic play sorcerer sorceress sorcery spell summon witch wizard hexe zauberin
🧚	fairy	märchenfee fairytale fantasy myth person pixie tale wings elf elfe fee flügel geflügelt märchen mystisch wesen
🧚‍♂️	man fairy	männliche fee fairytale fantasy myth oberon person pixie puck tale wings zauberer
🧚‍♀️	woman fairy	fee fairytale fantasy myth person pixie tale titania wings
🧛	vampire	vampir blood dracula fangs halloween scary supernatural teeth undead blutsauger person reißzähne untot untoter zähne
🧛‍♂️	man vampire	männlicher vampir blood fangs halloween scary supernatural teeth undead dracula untoter
🧛‍♀️	woman vampire	weiblicher vampir blood fangs halloween scary supernatural teeth undead untoter
🧜	merperson	wassermensch creature fairytale folklore ocean sea siren trident märchen meerjungfrau meermann nixe person sirene wasserfrau wassermann
🧜‍♂️	merman	wassermann creature fairytale folklore neptune ocean poseidon sea siren trident triton
🧜‍♀️	mermaid	meerjungfrau creature fairytale folklore merwoman ocean sea siren trident nixe wasserfrau
🧝	elf	e elves enchantment fantasy folklore magic magical myth elbe elben elbin elfe herr der ringe magie magisch person
🧝‍♂️	man elf	elves enchantment fantasy folklore magic magical myth alb elbe magisch
🧝‍♀️	woman elf	elfe elves enchantment fantasy folklore magic magical myth elbin magisch
🧞	genie	flaschengeist djinn fantasy jinn lamp myth rub wishes aladdin aladin dschinn lampe person wunderlampe wünsche
🧞‍♂️	man genie	männlicher flaschengeist djinn fantasy jinn lamp myth rub wishes dschinn
🧞‍♀️	woman genie	weiblicher flaschengeist djinn fantasy jinn lamp myth rub wishes dschinn
🧟	zombie	apocalypse dead halloween horror scary undead walking apokalypse person untot untoter wandelnder toter
🧟‍♂️	man zombie	männlicher apocalypse dead halloween horror scary undead walking untoter wandelnder toter
🧟‍♀️	woman zombie	weiblicher apocalypse dead halloween horror scary undead walking untote wandelnde tote
🧌	troll	fairy fantasy monster tale trolling gruslig kobold märchen ork ungeheuer
💆	person getting massage	die eine kopfmassage bekommt face headache relax relaxing salon soothe spa tension therapy treatment behandlung entspannen kopfschmerzen migräne therapie
💆‍♂️	man getting massage	mann der eine kopfmassage bekommt face headache relax relaxing salon soothe spa tension therapy treatment entspannen kopfschmerzen
💆‍♀️	woman getting massage	frau die eine kopfmassage bekommt face headache relax relaxing salon soothe spa tension therapy treatment behandlung entspannen entspannend gesicht kopf kopfschmerzen kopfweh lindern relaxen therapie verspannung
💇	person getting haircut	beim haareschneiden barber beauty chop cosmetology cut groom hair parlor shears style friseur friseurin friseuse frisör frisörin frisur haare haarschnitt schere
💇‍♂️	man getting haircut	mann beim haareschneiden barber beauty chop cosmetology cut groom hair parlor person shears style friseur frisur haarschnitt salon schere
💇‍♀️	woman getting haircut	frau beim haareschneiden barber beauty chop cosmetology cut groom hair parlor person shears style friseur haarschnitt schere
🚶	person walking	fußgänger in amble gait hike man pace pedestrian stride stroll walk fußgängerin gehen gehend schlendern schlurfen wandern
🚶‍♂️	man walking	fußgänger amble gait hike pace pedestrian stride stroll walk gehen mann spaziergang
🚶‍♀️	woman walking	fußgängerin amble gait hike man pace pedestrian stride stroll walk frau gehen schlendern spazieren spaziergang
🚶‍➡️	person walking: facing right	fußgänger in nach rechts amble gait hike man pace pedestrian stride stroll walk fußgängerin gehen gehend schlendern schlurfen wandern
🚶‍♀️‍➡️	woman walking: facing right	fußgängerin nach rechts amble gait hike man pace pedestrian stride stroll walk frau gehen schlendern spazieren spaziergang
🚶‍♂️‍➡️	man walking: facing right	fußgänger nach rechts amble gait hike pace pedestrian stride stroll walk gehen mann spaziergang
🧍	person standing	stehende stand mensch stehen
🧍‍♂️	man standing	stehender mann stand stehen
🧍‍♀️	woman standing	stehende frau stand stehen
🧎	person kneeling	kniende kneel knees fersensitz knien kniend meditation meditieren mensch seiza zazen
🧎‍♂️	man kneeling	kniender mann kneel knees kniend
🧎‍♀️	woman kneeling	kniende frau kneel knees kniend
🧎‍➡️	person kneeling: facing right	kniende nach rechts kneel knees fersensitz knien kniend meditation meditieren mensch seiza zazen
🧎‍♀️‍➡️	woman kneeling: facing right	kniende frau nach rechts kneel knees kniend
🧎‍♂️‍➡️	man kneeling: facing right	kniender mann nach rechts kneel knees kniend
🧑‍🦯	person with white cane	mit langstock accessibility blind probing barrierefreiheit blindenstock
🧑‍🦯‍➡️	person with white cane: facing right	mit langstock nach rechts accessibility blind probing barrierefreiheit blindenstock
👨‍🦯	man with white cane	mann mit langstock accessibility blind probing barrierefreiheit behinderung blindenstock gehstock mensch person sehbehindert
👨‍🦯‍➡️	man with white cane: facing right	mann mit langstock nach rechts accessibility blind probing barrierefreiheit behinderung blindenstock gehstock mensch person sehbehindert
👩‍🦯	woman with white cane	frau mit langstock accessibility blind probing barrierefreiheit behinderung blindenstock gehstock mensch person
👩‍🦯‍➡️	woman with white cane: facing right	frau mit langstock nach rechts accessibility blind probing barrierefreiheit behinderung blindenstock gehstock mensch person
🧑‍🦼	person in motorized wheelchair	elektrischem rollstuhl accessibility barrierefreiheit
🧑‍🦼‍➡️	person in motorized wheelchair: facing right	elektrischem rollstuhl nach rechts accessibility barrierefreiheit
👨‍🦼	man in motorized wheelchair	mann elektrischem rollstuhl accessibility barrierefreiheit behinderung mensch person
👨‍🦼‍➡️	man in motorized wheelchair: facing right	mann elektrischem rollstuhl nach rechts accessibility barrierefreiheit behinderung mensch person
👩‍🦼	woman in motorized wheelchair	frau elektrischem rollstuhl accessibility barrierefreiheit behinderung mensch person
👩‍🦼‍➡️	woman in motorized wheelchair: facing right	frau elektrischem rollstuhl nach rechts accessibility barrierefreiheit behinderung mensch person
🧑‍🦽	person in manual wheelchair	manuellem rollstuhl accessibility barrierefreiheit
🧑‍🦽‍➡️	person in manual wheelchair: facing right	manuellem rollstuhl nach rechts accessibility barrierefreiheit
👨‍🦽	man in manual wheelchair	mann manuellem rollstuhl accessibility barrierefreiheit behinderung mensch person
👨‍🦽‍➡️	man in manual wheelchair: facing right	mann manuellem rollstuhl nach rechts accessibility barrierefreiheit behinderung mensch person
👩‍🦽	woman in manual wheelchair	frau manuellem rollstuhl accessibility barrierefreiheit behinderung mensch person
👩‍🦽‍➡️	woman in manual wheelchair: facing right	frau manuellem rollstuhl nach rechts accessibility barrierefreiheit behinderung mensch person
🏃	person running	laufende fast hurry marathon move quick race racing run rush speed eilig joggen laufen läufer läuferin rennen schnell sport
🏃‍♂️	man running	laufender mann fast hurry marathon move quick race racing run rush speed joggen jogger laufen
🏃‍♀️	woman running	laufende frau fast hurry marathon move quick race racing run rush speed athlet athletin joggen joggerin laufen läufer läuferin rennen renner rennerin rennt schell
🏃‍➡️	person running: facing right	laufende nach rechts fast hurry marathon move quick race racing run rush speed eilig joggen laufen läufer läuferin rennen schnell sport
🏃‍♀️‍➡️	woman running: facing right	laufende frau nach rechts fast hurry marathon move quick race racing run rush speed athlet athletin joggen joggerin laufen läufer läuferin rennen renner rennerin rennt schell
🏃‍♂️‍➡️	man running: facing right	laufender mann nach rechts fast hurry marathon move quick race racing run rush speed joggen jogger laufen
💃	woman dancing	tanzende frau dance dancer elegant festive flair flamenco groove let s salsa tango festlich schwung tanz tanzen tänzerin
🕺	man dancing	tanzender mann dance dancer elegant festive flair flamenco groove let s salsa tango festlich schwung tanz tanzen tänzer
🕴️	person in suit levitating	schwebender mann im anzug business geschäftlich
👯	people with bunny ears	personen mit hasenohren bestie bff counterpart dancer double ear identical pair party partying soulmate twin twinsies bunnys doppelt leute person seelenverwandt tanzen tänzerinnen zwillinge
👯‍♂️	men with bunny ears	männer mit hasenohren bestie bff counterpart dancer double ear identical pair party partying people soulmate twin twinsies bunnys tanzen zwillinge
👯‍♀️	women with bunny ears	frauen mit hasenohren bestie bff counterpart dancer double ear identical pair party partying people soulmate twin twinsies bunnys
🧖	person in steamy room	dampfsauna day luxurious pamper relax sauna spa steam steambath unwind abschalten dampfbad entspannen frau luxuriös relaxen
🧖‍♂️	man in steamy room	mann dampfsauna day luxurious pamper relax sauna spa steam steambath unwind
🧖‍♀️	woman in steamy room	frau dampfsauna day luxurious pamper relax sauna spa steam steambath unwind
🧗	person climbing	bergsteiger in climb climber mountain rock scale up fels kletterer klettern sport
🧗‍♂️	man climbing	bergsteiger climb climber mountain rock scale up
🧗‍♀️	woman climbing	bergsteigerin climb climber mountain rock scale up bergsteiger
🤺	person fencing	fechter in fencer sword fechten schwert sport
🏇	horse racing	pferderennen jockey racehorse riding sport auf pferd schnell um die wette wetten
⛷️	skier	skifahrer in ski snow schnee skifahrerin sport
🏂	snowboarder	in ski snow snowboard sport snowboarden snowboarderin
🏌️	person golfing	golfer in ball birdie caddy driving golf green pga putt range tee abschlagplatz golferin golfspieler golfspielerin sport sportler sportlerin
🏌️‍♂️	man golfing	golfer ball birdie caddy driving golf green pga putt range tee golfen golfspieler mann
🏌️‍♀️	woman golfing	golferin ball birdie caddy driving golf green pga putt range tee frau golfen golfspielerin
🏄	person surfing	surfer in beach ocean sport surf swell waves surfboard surfbrett surfen surferin wassersport wellenreiten wellenreiter wellenreiterin
🏄‍♂️	man surfing	surfer beach ocean sport surf swell waves mann wellenreiten
🏄‍♀️	woman surfing	surferin beach ocean person sport surf surfer swell waves frau strand surfbrett wellen wellenreiten
🚣	person rowing boat	im ruderboot canoe cruise fishing lake oar paddle raft river row rowboat angeln boot kanu paddel rudern sport
🚣‍♂️	man rowing boat	mann im ruderboot canoe cruise fishing lake oar paddle raft river row rowboat boot rudern
🚣‍♀️	woman rowing boat	frau im ruderboot canoe cruise fishing lake oar paddle raft river row rowboat boot bootfahrerin ruder ruderin rudern see
🏊	person swimming	schwimmer in freestyle sport swim swimmer triathlon kraulen pool schwimmbecken schwimmen schwimmerin wasser
🏊‍♂️	man swimming	schwimmer freestyle sport swim swimmer triathlon kraulen pool schwimmbad schwimmen
🏊‍♀️	woman swimming	schwimmerin freestyle man sport swim swimmer triathlon frau kraulen pool schwimmbad schwimmen
⛹️	person bouncing ball	mit athletic basketball championship dribble net player throw basketballer basketballspieler basketballspielerin dribbeln sport sportler sportlerin
⛹️‍♂️	man bouncing ball	mann mit athletic basketball championship dribble net player throw ballsport handball
⛹️‍♀️	woman bouncing ball	frau mit athletic basketball championship dribble net player throw ballsport basketballspieler handball sport
🏋️	person lifting weights	gewichtheber in barbell bodybuilder deadlift lifter powerlifting weight weightlifter workout gewicht gewichtheberin hantel muskeln schwer sport stark training
🏋️‍♂️	man lifting weights	gewichtheber barbell bodybuilder deadlift lifter powerlifting weight weightlifter workout gewicht heben mann
🏋️‍♀️	woman lifting weights	gewichtheberin barbell bodybuilder deadlift lifter powerlifting weight weightlifter workout frau gewicht heben gewichte gewichteheberin
🚴	person biking	radfahrer in bicycle bicyclist bike cycle cyclist riding sport fahrrad rad radeln radfahren radfahrerin tour de france
🚴‍♂️	man biking	radfahrer bicycle bicyclist bike cycle cyclist riding sport fahrrad mann rad
🚴‍♀️	woman biking	radfahrerin bicycle bicyclist bike cycle cyclist riding sport fahrrad fahrradfahrerin frau frauen rad radeln radlerin
🚵	person mountain biking	mountainbiker in bicycle bicyclist bike cycle cyclist riding sport fahrrad mountainbikerin mountainbiking rad radfahren radfahrer radfahrerin tour de france
🚵‍♂️	man mountain biking	mountainbiker bicycle bicyclist bike cycle cyclist riding sport fahrrad mann mountainbike rad
🚵‍♀️	woman mountain biking	mountainbikerin bicycle bicyclist bike cycle cyclist riding sport fahrrad fahrradfahrerin frau bikerin mountainbike rad radeln radfahrerin
🤸	person cartwheeling	rad schlagende active cartwheel excited flip gymnastics happy somersault akrobatik bodenturnen gymnastik schlagen radschlag sport turner turnerin
🤸‍♂️	man cartwheeling	rad schlagender mann active cartwheel excited flip gymnastics happy somersault akrobatik bodenturnen gymnastik person schlagen radschlag sport turner
🤸‍♀️	woman cartwheeling	rad schlagende frau active cartwheel excited flip gymnastics happy somersault akrobatik bodenturnen gymnastik person schlagen radschlag sport turnerin
🤼	people wrestling	ringer in combat duel grapple ring tournament wrestle catchen catcher person ringen ringkampf sport sportler wrestler
🤼‍♂️	men wrestling	ringende männer combat duel grapple ring tournament wrestle catchen catcher ringen ringer ringkampf sport wrestler
🤼‍♀️	women wrestling	ringende frauen combat duel grapple ring tournament wrestle catchen catcherin person ringen ringer ringerin ringkampf sport wrestlerin
🤽	person playing water polo	wasserballspieler in sport swimming waterpolo schwimmsport sportler sportlerin wasser wasserball wasserballspielerin wassersport
🤽‍♂️	man playing water polo	wasserballspieler sport swimming waterpolo mann person schwimmsport sportler wasser wasserball wassersport
🤽‍♀️	woman playing water polo	wasserballspielerin sport swimming waterpolo ballspiele frau person schwimmsport sportlerin wasser wasserball wassersport
🤾	person playing handball	handballspieler in athletics ball catch chuck hurl lob pitch sport throw toss handballer handballerin handballspielerin schleudern sportler werfen
🤾‍♂️	man playing handball	handballspieler athletics ball catch chuck hurl lob pitch sport throw toss mann
🤾‍♀️	woman playing handball	handballspielerin athletics ball catch chuck hurl lob pitch sport throw toss frau handballerin person schleudern sportlerin werfen
🤹	person juggling	jongleur in act balance balancing handle juggle manage multitask skill artist artistin geschickt jongleurin jongleuse jonglieren multitasking zirkus
🤹‍♂️	man juggling	jongleur act balance balancing handle juggle manage multitask skill artist entertainer geschickt jonglieren mann multitasking person unterhalter zirkus
🤹‍♀️	woman juggling	jongleurin act balance balancing handle juggle manage multitask skill frau geschickt jonglieren multitasking
🧘	person in lotus position	im lotossitz cross legged legs meditation peace relax serenity yoga yogi zen burmesischer sitz frau lotussitz schneidersitz
🧘‍♂️	man in lotus position	mann im lotossitz cross legged legs meditation peace relax serenity yoga yogi zen
🧘‍♀️	woman in lotus position	frau im lotossitz cross legged legs meditation peace relax serenity yoga yogi zen
🛀	person taking bath	badende bathtub tub bad baden badewanne badezimmer dusche entspannen
🛌	person in bed	im bett liegende bedtime good goodnight hotel nap night sleep tired zzz gute nacht heia müde nachtruhe schlaf schön schlafen
🧑‍🤝‍🧑	people holding hands	sich an den händen haltende personen bae bestie bff couple dating flirt friends hand hold twins händchen halten hände menschen paar pärchen
👭	women holding hands	händchen haltende frauen bae bestie bff couple dating flirt friends girls hand hold sisters twins halten paar pärchen aus frau und frau
👫	woman and man holding hands	mann und frau halten hände bae bestie bff couple dating flirt friends hand hold twins händchen paar pärchen aus
👬	men holding hands	händchen haltende männer bae bestie bff boys brothers couple dating flirt friends hand hold twins halten paar pärchen aus mann und mann zwillinge
💏	kiss	sich küssendes paar anniversary babe bae couple date dating heart love mwah person romance together xoxo frau herz kuss küssen mann
👩‍❤️‍💋‍👨	kiss: woman, man	sich küssendes paar frau mann anniversary babe bae couple date dating heart love mwah person romance together xoxo herz kuss küssen
👨‍❤️‍💋‍👨	kiss: man, man	sich küssendes paar mann mann anniversary babe bae couple date dating heart love mwah person romance together xoxo frau herz kuss küssen
👩‍❤️‍💋‍👩	kiss: woman, woman	sich küssendes paar frau frau anniversary babe bae couple date dating heart love mwah person romance together xoxo herz kuss küssen mann
💑	couple with heart	liebespaar anniversary babe bae dating kiss love person relationship romance together you frau herz liebe mann paar
👩‍❤️‍👨	couple with heart: woman, man	liebespaar frau mann anniversary babe bae dating kiss love person relationship romance together you herz liebe paar
👨‍❤️‍👨	couple with heart: man, man	liebespaar mann mann anniversary babe bae dating kiss love person relationship romance together you frau herz liebe paar
👩‍❤️‍👩	couple with heart: woman, woman	liebespaar frau frau anniversary babe bae dating kiss love person relationship romance together you herz liebe mann paar
👨‍👩‍👦	family: man, woman, boy	familie mann frau und junge child kind mutter vater
👨‍👩‍👧	family: man, woman, girl	familie mann frau und mädchen child junge kind mutter vater
👨‍👩‍👧‍👦	family: man, woman, girl, boy	familie mann frau mädchen und junge child kind mutter vater
👨‍👩‍👦‍👦	family: man, woman, boy, boy	familie mann frau junge und junge child kind mutter vater
👨‍👩‍👧‍👧	family: man, woman, girl, girl	familie mann frau mädchen und mädchen child junge kind mutter vater
👨‍👨‍👦	family: man, man, boy	familie mann mann und junge child kind mutter vater
👨‍👨‍👧	family: man, man, girl	familie mann mann und mädchen child junge kind mutter vater
👨‍👨‍👧‍👦	family: man, man, girl, boy	familie mann mann mädchen und junge child kind mutter vater
👨‍👨‍👦‍👦	family: man, man, boy, boy	familie mann mann junge und junge child kind mutter vater
👨‍👨‍👧‍👧	family: man, man, girl, girl	familie mann mann mädchen und mädchen child junge kind mutter vater
👩‍👩‍👦	family: woman, woman, boy	familie frau frau und junge child kind mutter vater
👩‍👩‍👧	family: woman, woman, girl	familie frau frau und mädchen child junge kind mutter vater
👩‍👩‍👧‍👦	family: woman, woman, girl, boy	familie frau frau mädchen und junge child kind mutter vater
👩‍👩‍👦‍👦	family: woman, woman, boy, boy	familie frau frau junge und junge child kind mutter vater
👩‍👩‍👧‍👧	family: woman, woman, girl, girl	familie frau frau mädchen und mädchen child junge kind mutter vater
👨‍👦	family: man, boy	familie mann junge child kind mutter vater
👨‍👦‍👦	family: man, boy, boy	familie mann junge und junge child kind mutter vater
👨‍👧	family: man, girl	familie mann mädchen child junge kind mutter vater
👨‍👧‍👦	family: man, girl, boy	familie mann mädchen und junge child kind mutter vater
👨‍👧‍👧	family: man, girl, girl	familie mann mädchen und mädchen child junge kind mutter vater
👩‍👦	family: woman, boy	familie frau junge child kind mutter vater
👩‍👦‍👦	family: woman, boy, boy	familie frau junge und junge child kind mutter vater
👩‍👧	family: woman, girl	familie frau mädchen child junge kind mutter vater
👩‍👧‍👦	family: woman, girl, boy	familie frau mädchen und junge child kind mutter vater
👩‍👧‍👧	family: woman, girl, girl	familie frau mädchen und mädchen child junge kind mutter vater
🗣️	speaking head	sprechender kopf face silhouette speak gesicht sprechen sprechend sprechende person
👤	bust in silhouette	einer büste mysterious shadow person
👥	busts in silhouette	mehrerer büsten bff bust everyone friend friends people personen
🫂	people hugging	sich umarmende personen comfort embrace farewell friendship goodbye hello hug love thanks abschied danke drücken drücker freundschaft hallo liebe tschüss umarmung
👪	family	familie child junge kind mutter vater
🧑‍🧑‍🧒	family: adult, adult, child	familie 2 erwachsene 1 kind erwachsener
🧑‍🧑‍🧒‍🧒	family: adult, adult, child, child	familie 2 erwachsene 2 kinder erwachsener kind
🧑‍🧒	family: adult, child	familie 1 erwachsene r 1 kind erwachsener
🧑‍🧒‍🧒	family: adult, child, child	familie 1 erwachsene r 2 kinder erwachsener kind
👣	footprints	fußabdrücke barefoot clothing footprint omw print walk abdruck auf dem weg fuß fußabdruck
🫆	fingerprint	fingerabdruck clue crime detective forensics identity mystery print safety trace forensik identität sicherheit`],
  ['Animals & Nature', `
🐵	monkey face	affengesicht animal banana affe banane dschungel gesicht tier zoo
🐒	monkey	affe animal banana tier
🦍	gorilla	animal affe gesicht tier
🦧	orangutan	orang utan animal ape monkey affe tier
🐶	dog face	hundegesicht adorbs animal pet puppies puppy gesicht hund tier treu wau wuff
🐕	dog	hund animal animals dogs pet haustier tier wau wuff
🦮	guide dog	blindenhund accessibility animal blind barrierefreiheit behinderung hund sehbehindert tier
🐕‍🦺	service dog	assistenzhund accessibility animal assistance assistenz barrierefreiheit behinderung hund tier
🐩	poodle	pudel animal dog fluffy hund tier
🐺	wolf	animal face gesicht tier wolfsgesicht
🦊	fox	fuchs animal face fuchsgesicht gesicht tier
🦝	raccoon	waschbär animal curious sly klug neugierig schlau tier
🐱	cat face	katzengesicht animal kitten kitty pet gesicht katze miau miez miezekatze tier
🐈	cat	katze animal animals cats kitten pet haustier miau tier
🐈‍⬛	black cat	schwarze katze animal feline halloween meow unlucky kater miau pech schwarz schwarzer tier unglück
🦁	lion	löwe alpha animal face leo mane order rawr roar safari strong zodiac gesicht löwengesicht sternzeichen tier tierkreis
🐯	tiger face	tigergesicht animal big cat predator gesicht raubkatze tier
🐅	tiger	animal big cat predator zoo tier
🐆	leopard	animal big cat predator zoo gepunktet punkte raubkatze raubtier tier
🐴	horse face	pferdegesicht animal dressage equine farm horses gesicht pferd pferdekopf tier
🫎	moose	elch alces animal antlers elk mammal geweih säugetier tier
🫏	donkey	esel animal ass burro hinny mammal mule stubborn austreten dickschädel dummkopf maultier säugetier störrisch stur tier
🐎	horse	pferd animal equestrian farm racehorse racing rennen rennpferd tier
🦄	unicorn	einhorn face einhorngesicht gesicht
🦓	zebra	animal stripe streifen tier
🦌	deer	hirsch animal gesicht tier
🦬	bison	animal buffalo herd wisent büffel herde ochse tier
🐮	cow face	kuhgesicht animal farm milk moo gesicht kuh tier
🐂	ox	ochse animal animals bull farm taurus zodiac kuh sternzeichen stier tier tierkreis
🐃	water buffalo	wasserbüffel animal zoo büffel tier wasser
🐄	cow	kuh animal animals farm milk moo bauernhof muh tier
🐷	pig face	schweinegesicht animal bacon farm pork gesicht schwein tier
🐖	pig	schwein animal bacon farm pork sow bauernhof sau tier
🐗	boar	wildschwein animal pig eber schwein tier
🐽	pig nose	schweinerüssel animal face farm smell snout nase schwein tier
🐏	ram	widder animal aries horns male sheep zodiac zoo schaf sternzeichen tierkreis
🐑	ewe	schaf animal baa farm female fluffy lamb sheep wool bock mäh tier widder wolle
🐐	goat	ziege animal capricorn farm milk zodiac steinbock sternzeichen tier tierkreis
🐪	camel	dromedar animal desert dromedary hump one einhöckrig kamel tier wüste
🐫	two-hump camel	kamel animal bactrian desert tier wüste zweihöckrig
🦙	llama	lama alpaca animal guanaco vicuña wool alpaka anden kamel tier wolle
🦒	giraffe	animal spots flecken tier
🐘	elephant	elefant animal tier
🦣	mammoth	mammut animal extinction large tusk wooly aussterben groß natur stoßzahn tier wollig
🦏	rhinoceros	nashorn animal rhinozeros tier
🦛	hippopotamus	nilpferd animal hippo flusspferd tier
🐭	mouse face	mäusegesicht animal gesicht maus mausgesicht nagetier tier
🐁	mouse	maus animal animals nage tier
🐀	rat	ratte animal nagetier tier
🐹	hamster	animal face pet gesicht hamstergesicht tier
🐰	rabbit face	hasengesicht animal bunny pet gesicht hase kaninchen karnickel langohr mümmelmann nager nagetier tier
🐇	rabbit	hase animal bunny pet kaninchen karnickel mümmelmann nagetier tier
🐿️	chipmunk	streifenhörnchen animal squirrel tier
🦫	beaver	biber animal dam teeth biberschwanz biberzahn damm natur otter tier
🦔	hedgehog	igel animal spiny stachelig stacheln tier
🦇	bat	fledermaus animal vampire tier vampir
🐻	bear	bär animal face grizzly growl honey bärengesicht gesicht tier
🐻‍❄️	polar bear	eisbär animal arctic white arktis nordpol weiß
🐨	koala	animal australia bear down face marsupial under koalabär koalagesicht tier
🐼	panda	animal bamboo face gesicht pandabär pandagesicht tier
🦥	sloth	faultier lazy slow faul langsam tier träge
🦦	otter	animal fishing playful fischen tier verspielt
🦨	skunk	stinktier animal stink stinken tier
🦘	kangaroo	känguru animal joey jump marsupial australien beuteltier down under hüpfen quokka skippy springen tier wallaby
🦡	badger	dachs animal honey pester dachse frechdachs honigdachs ratel tier
🐾	paw prints	tatzenabdrücke feet paws print abdruck tatzen tier
🦃	turkey	truthahn bird gobble thanksgiving geflügel pute
🐔	chicken	huhn animal bird ornithology geflügel henne tier tierkopf
🐓	rooster	hahn animal bird ornithology tier
🐣	hatching chick	schlüpfendes küken animal baby bird egg ei in eierschale piep schlüpfen tier vogel
🐤	baby chick	küken animal bird ornithology kükenkopf tier
🐥	front-facing baby chick	küken von vorne animal bird newborn ornithology geflügel in frontansicht tier
🐦	bird	vogel animal ornithology papagei taube tier vogelkopf
🐧	penguin	pinguin animal antarctica bird ornithology pinguinkopf tier vogel
🕊️	dove	taube bird fly ornithology peace fliegen friede frieden friedenstaube vogel
🦅	eagle	adler animal bird ornithology tier vogel
🦆	duck	ente animal bird ornithology tier vogel
🦢	swan	schwan animal bird cygnet duckling ornithology ugly hässliches entlein tier vogel
🦉	owl	eule animal bird ornithology wise raubvogel tier uhu vogel weise
🦤	dodo	animal bird extinction large ornithology aussterben dronte groß mauritius natur tier vogel
🪶	feather	feder bird flight light plumage federleicht federn fliegen gefieder leicht vogelfeder
🦩	flamingo	animal bird flamboyant ornithology tropical bunt farbenfroh rosa tier tropen tropisch vogel
🦚	peacock	pfau animal bird colorful ornithology ostentatious peahen pretty proud bunt stolz stolzieren tier vogel
🦜	parrot	papagei animal bird ornithology pirate talk ausplaudern pirat plappern sprechen tier vogel wiederholen
🪽	wing	flügel angelic ascend aviation bird fly flying heavenly mythology soar engel engelsflügel federn fliegen flug himmlisch mythologie vogel
🐦‍⬛	black bird	schwarzer vogel animal beak caw corvid crow ornithology raven rook amsel krächzen krähe rabe schnabel schwarz tier
🪿	goose	gans animal bird duck flock fowl gaggle gander geese honk ornithology silly blöd dumm dumme gänserich ganter geflügel schnattern tier vogel
🐦‍🔥	phoenix	phönix ascend ascension emerge fantasy firebird glory immortal rebirth reincarnation reinvent renewal revival revive rise transform asche fabelwesen feuer feuervogel reinkarnation tier vogel wiedergeburt
🐸	frog	frosch animal face froschgesicht gesicht grün quak tier
🐊	crocodile	krokodil animal zoo reptil schnappi tier
🐢	turtle	schildkröte animal terrapin tortoise tier
🦎	lizard	eidechse animal reptile reptil
🐍	snake	schlange animal bearer ophiuchus serpent zodiac schlangenträger sternzeichen tier tierkreis
🐲	dragon face	drachengesicht animal fairy fairytale tale drache gesicht märchen tier
🐉	dragon	drache animal fairy fairytale knights tale chinesisch neujahr märchen tier
🦕	sauropod	sauropode brachiosaurus brontosaurus dinosaur diplodocus dino dinosaurier saurier
🦖	T-Rex	dinosaur tyrannosaurus dino dinosaurier saurier tree
🐳	spouting whale	blasender wal animal beach face ocean meer ozean tier
🐋	whale	wal animal beach ocean ozean tier
🐬	dolphin	delfin animal beach flipper ocean meer ozean strand tier
🦭	seal	seehund animal lion ocean sea meer ozean robbe seelöwe tier
🐟	fish	fisch animal dinner fishes fishing pisces zodiac aquarium fische meehr sternzeichen tier tierkreis
🐠	tropical fish	tropenfisch animal fishes fisch tier
🐡	blowfish	kugelfisch animal fish fisch kugelrund meer tier
🦈	shark	hai animal fish fisch haifisch meer tier
🐙	octopus	oktopus animal creature ocean krake meer tier tintenfisch
🐚	spiral shell	schneckenhaus animal beach conch sea muschel strand tier
🪸	coral	koralle change climate ocean reef sea great barrier klimawandel korallenriff meer ozean riff tier
🪼	jellyfish	qualle animal aquarium burn invertebrate jelly life marine ocean ouch plankton sea sting stinger tentacles autsch brennen gallert glibber meer meeresbewohner meerestier nesseltier ozean tentakeln
🦀	crab	krebs cancer zodiac krabbe meer sternzeichen strand tierkreis
🦞	lobster	hummer animal bisque claws seafood meeresfrucht meeresfrüchte meerestier scheren tier
🦐	shrimp	garnele food shellfish small gourmet krustentier meeresfrucht
🦑	squid	tintenfisch animal food mollusk kalmar tier
🦪	oyster	auster diving pearl meer muschel perle tauchen tier
🐌	snail	schnecke animal escargot garden nature slug langsam tier
🦋	butterfly	schmetterling insect pretty insekt schön
🐛	bug	raupe animal garden insect gefräßig insekt tier
🐜	ant	ameise animal garden insect insekt tier
🐝	honeybee	biene animal bee bumblebee honey insect nature spring honig honigbiene hummel insekt maja natur summ tier
🪲	beetle	käfer animal bug insect insekt krabbeltier minzkäfer tier wanze
🐞	lady beetle	marienkäfer animal garden insect ladybird ladybug nature glückskäfer insekt käfer krabbel punkte tier
🦗	cricket	grille animal bug grasshopper insect orthoptera grashüpfer heuschrecke insekt tier zikade
🪳	cockroach	kakerlake animal insect pest roach insekt käfer krabbeln krabbeltier küchenschabe la cucaracha schabe tier
🕷️	spider	spinne animal insect insekt tier
🕸️	spider web	spinnennetz netz spinne
🦂	scorpion	skorpion scorpio scorpius zodiac horoskop sternzeichen tierkreis
🦟	mosquito	mücke bite disease fever insect malaria pest virus biss fieber insekt insektenbiss insektenstich krankheit moskito schnake stechmücke stich tier
🪰	fly	fliege animal disease insect maggot pest rotting fliegen insekt krankheit made mücke plage schmeißfliege tier verwesen
🪱	worm	wurm animal annelid earthworm parasite insekt natur parasit regenwurm ringelwurm tier
🦠	microbe	mikrobe amoeba bacteria science virus amöbe amöben bakterie bakterien einzeller medizin wissenschaft
💐	bouquet	blumenstrauß anniversary birthday date flower love plant romance blumen
🌸	cherry blossom	kirschblüte flower plant spring springtime blume blüte kirsche pflanze
💮	white flower	blumenstempel blume
🪷	lotus	lotusblüte beauty buddhism calm flower hinduism peace purity serenity blume buddhismus erleuchtung gleichmut hinduismus liebe lotosblume pflanze reinheit ruhe schönheit
🏵️	rosette	plant pflanze
🌹	rose	beauty elegant flower love plant red valentine blume blüte pflanze
🥀	wilted flower	welke blume dying am sterben sterbend verwelkt welk welkende
🌺	hibiscus	hibiskus flower plant blume blüte pflanze rosa
🌻	sunflower	sonnenblume flower outdoors plant sun blume blüte pflanze sonne
🌼	blossom	gelbe blüte buttercup dandelion flower plant blume pflanze
🌷	tulip	tulpe blossom flower growth plant blume blüte pflanze
🪻	hyacinth	hyazinthe bloom bluebonnet flower indigo lavender lilac lupine plant purple shrub snapdragon spring violet blaue wiesenlupine blühen blume blüte frühling lavendel lila löwenmaul pflanze violett
🌱	seedling	spross plant sapling sprout young junge pflanze
🪴	potted plant	topfpflanze decor grow house nurturing pot dekor grünpflanze haus pflanze pflegen wachsen zimmerpflanze
🌲	evergreen tree	nadelbaum christmas forest pine baum pflanze tannenbaum
🌳	deciduous tree	laubbaum forest green habitat shedding baum blätter grün laub pflanze wald
🌴	palm tree	palme beach plant tropical baum kokusnuss oase pflanze strand tropen
🌵	cactus	kaktus desert drought nature plant dürre natur pflanze trockenzeit wüste
🌾	sheaf of rice	reisähre ear grain grains plant ähre pflanze reis reispflanze
🌿	herb	kräuter leaf plant blätter pflanze
☘️	shamrock	kleeblatt irish plant grün pflanze
🍀	four leaf clover	glücksklee 4 irish lucky plant blatt glück klee kleeblatt pflanze silverster vier vierblättrig vierblättriges
🍁	maple leaf	ahornblatt falling ahorn blatt herbst laub pflanze
🍂	fallen leaf	laub autumn fall falling blatt blätter fallendes herbst pflanze
🍃	leaf fluttering in wind	blätter im blow flutter blatt laub pflanze
🪹	empty nest	leeres branch home nesting heim nestbau nisten vogelnest zuhause
🪺	nest with eggs	mit eiern bird branch egg nesting heim blauen nestbau nisten vogelnest zuhause
🍄	mushroom	fliegenpilz fungus toadstool giftig pilz
🪾	leafless tree	kahler baum bare barren branches dead drought trunk winter wood dürr kahl karg trocken`],
  ['Food & Drink', `
🍇	grapes	trauben dionysus fruit grape frucht obst traube wein
🍈	melon	honigmelone cantaloupe fruit frucht melone obst
🍉	watermelon	wassermelone fruit frucht melone obst wasser
🍊	tangerine	mandarine c citrus fruit nectarine orange vitamin apfelsine frucht obst
🍋	lemon	zitrone citrus fruit sour frucht obst sauer zitrusfrucht
🍋‍🟩	lime	limette acidity citrus cocktail fruit garnish key margarita mojito refreshing salsa sour tangy tequila tropical zest essen frucht obst saft sauer tropisch zitrusfrucht
🍌	banana	banane fruit potassium frucht obst schale
🍍	pineapple	ananas colada fruit pina tropical frucht obst
🥭	mango	food fruit tropical essen frucht früchte obst shaker tropisch
🍎	red apple	roter apfel diet food fruit health ripe frucht obst rot
🍏	green apple	grüner apfel fruit frucht gesund grün obst
🍐	pear	birne fruit frucht obst
🍑	peach	pfirsich fruit frucht obst
🍒	cherries	kirschen berries cherry fruit red frucht kirsche obst
🍓	strawberry	erdbeere berry fruit beere essen frucht obst
🫐	blueberries	blaubeeren berries berry bilberry blue blueberry food fruit beere blau blaubeere essen frucht heidelbeere heidelbeeren lebensmittel nahrung obst
🥝	kiwi fruit	food frucht obst
🍅	tomato	tomate food fruit vegetable essen gemüse obst
🫒	olive	food essen grün lebensmittel nahrung olivenöl olivenzweig zweig
🥥	coconut	kokosnuss colada palm piña essen frucht palme
🥑	avocado	food fruit essen frucht
🍆	eggplant	aubergine vegetable gemüse
🥔	potato	kartoffel food vegetable essen gemüse
🥕	carrot	karotte food vegetable gemüse möhre mohrrübe
🌽	ear of corn	maiskolben crops farm maize maze gemüse mais
🌶️	hot pepper	peperoni chili paprika pfeffer pflanze scharf
🫑	bell pepper	paprika capsicum food vegetable essen gemüse gemüsepaprika grün lebensmittel nahrung peperoni
🥒	cucumber	gurke food pickle vegetable essen gemüse scheiben
🥬	leafy green	blattgemüse bok burgers cabbage choy kale lettuce salad blattgrün essen gemüse grünkohl grünzeug kohl kraut mangold pak choi pok salat salatblatt spinat
🥦	broccoli	brokkoli cabbage wild essen gemüse gemüsekohl kohl
🧄	garlic	knoblauch flavoring essen geschmack lebensmittel nahrung würze zutat
🧅	onion	zwiebel flavoring essen geschmack gewürz lebensmittel nahrung würze
🥜	peanuts	erdnuss food nut peanut vegetable essen
🫘	beans	bohnen food kidney legume small bohne essen gemüse hülsenfrucht kidneybohne lebensmittel
🌰	chestnut	kastanie almond plant marone
🫚	ginger root	ingwer beer health herb natural spice gesund gewürz ale ingwerbier scharf wurzel würzig
🫛	pea pod	erbsenschote beans beanstalk edamame legume soybean vegetable veggie bohne erbse erbsen essen gemüse hülsenfrucht hülsenfrüchte schote
🍄‍🟫	brown mushroom	brauner pilz food fungi fungus nature pizza portobello shiitake shroom spore sprout toppings truffle vegetable vegetarian veggie braun essen gemüse lebensmittel natur pflanze wald
🫜	root vegetable	wurzelgemüse beet food garden radish salad turnip vegetarian bete garten gemüse rote rübe wurzel
🍞	bread	brot carbs food grain loaf restaurant toast wheat brotlaib essen kohlenhydrate laib weißbrot weizen
🥐	croissant	bread breakfast crescent food french roll corissant französisch frühstück frühstückshörnchen
🥖	baguette bread	food french brot französisch frühstück
🫓	flatbread	fladenbrot arepa bread food gordita lavash naan pita brot essen lavasch lebensmittel nahrung
🥨	pretzel	brezel convoluted twisted brezen brezn essen gedreht oktoberfest
🥯	bagel	bakery bread breakfast schmear bäckerei backwaren brötchen essen frühstück pausenbrot
🥞	pancakes	pfannkuchen breakfast crêpe food hotcake pancake crepe eierpfannkuchen essen
🧇	waffle	waffel breakfast indecisive iron essen lebensmittel nahrung mit butter
🧀	cheese wedge	käsestück käse
🍖	meat on bone	fleischhachse fleisch knochen restaurant
🍗	poultry leg	hähnchenschenkel bone chicken drumstick hungry turkey fleisch geflügel hühnerbein restaurant
🥩	cut of meat	fleischstück chop lambchop porkchop red steak essen fleisch kotelett lammkotelett rot schnitzel schweinekotelett
🥓	bacon	breakfast food meat essen frühstücksspeck speck speckstreifen
🍔	hamburger	burger eat fast food hungry restaurant
🍟	french fries	pommes frites fast food fritten
🍕	pizza	cheese food hungry pepperoni slice pizzastück pizzeria
🌭	hot dog	hotdog frankfurter sausage essen wurst würstchen
🥪	sandwich	bread brot essen
🌮	taco	mexican essen mexikanisch
🌯	burrito	mexican wrap essen mexikanisch
🫔	tamale	food mexican pamonha wrapped burrito eingewickelt essen lebensmittel mexikanisch streetfood wrap
🥙	stuffed flatbread	döner falafel food gyro kebab wrap
🧆	falafel	chickpea meatball bällchen essen fleischbällchen kichererbsen lebensmittel nahrung
🥚	egg	ei breakfast food frühstück frühstücksei
🍳	cooking	spiegelei in bratpfanne breakfast easy egg fry frying over pan restaurant side sunny up braten kochen pfanne
🥘	shallow pan of food	pfannengericht casserole paella essen reispfanne
🍲	pot of food	topf mit essen soup stew eintopf gericht schüssel suppe
🫕	fondue	cheese chocolate food melted pot ski essen geschmolzen käse schokolade schweizerisch topf
🥣	bowl with spoon	schüssel mit löffel breakfast cereal congee oatmeal porridge brei cerealien essen frühstück haferbrei reisbrei suppe
🥗	green salad	salat food blattgemüse essen gesund grün
🍿	popcorn	corn movie pop kino snack
🧈	butter	dairy essen lebensmittel milchprodukt nahrung
🧂	salt	salz condiment flavor mad salty shaker taste upset gesalzen geschmack gewürz salzig salzstreuer würze zutat
🥫	canned food	konserve can büchse dose essen
🍱	bento box	food japanisches essen sushi
🍘	rice cracker	reiscracker food
🍙	rice ball	reisbällchen food japanese essen japanisch reis
🍚	cooked rice	reis in schüssel food essen
🍛	curry rice	reis mit food
🍜	steaming bowl	schüssel und essstäbchen chopsticks food noodle pho ramen soup chinesisches essen dampfend eiernudeln nudeln stäbchen suppe
🍝	spaghetti	food meatballs pasta restaurant essse nudeln mit tomatensoße
🍠	roasted sweet potato	geröstete süßkartoffel food essen gemüse geröstet
🍢	oden	food kebab restaurant seafood skewer stick japanisches gericht
🍣	sushi	food japanisches gericht restaurant
🍤	fried shrimp	frittierte garnele prawn tempura restaurant
🍥	fish cake with swirl	fischfrikadelle food pastry restaurant fisch spirale
🥮	moon cake	mondkuchen autumn festival yuèbǐng essen fest herbst kuchen mondfest pinyin yuebing
🍡	dango	dessert japanese skewer stick sweet japanisches gericht mochi kugeln auf einem spieß restaurant
🥟	dumpling	teigtasche empanada gyōza jiaozi pierogi potsticker chinesische essen kloß
🥠	fortune cookie	glückskeks prophecy essen prophezeiung
🥡	takeout box	takeaway schachtel chopsticks delivery food oyster pail chinesisches essen stäbchen
🍦	soft ice cream	softeis dessert food icecream restaurant serve sweet eis
🍧	shaved ice	wassereis dessert restaurant sweet eis sorbet zerstoßen
🍨	ice cream	eiscreme dessert food restaurant sweet eis eisbecher eisdiele
🍩	doughnut	donut breakfast dessert food sweet essen kuchen süß
🍪	cookie	keks chip chocolate dessert sweet plätchen
🎂	birthday cake	geburtstagskuchen bday celebration dessert happy pastry sweet essen feier geburtstag geburtstagstorte kerzen kuchen lebensmittel torte
🍰	shortcake	torte cake dessert pastry slice sweet kuchen kuchenstück stück tortenstück
🧁	cupcake	bakery dessert sprinkles sugar sweet treat bäckerei essen gebäck kalorienbombe konditorei muffin nachspeise streusel süß zucker
🥧	pie	kuchen apple filling fruit meat pastry pumpkin slice essen füllung gebäck pastete torte
🍫	chocolate bar	schokoladentafel candy dessert halloween sweet tooth essen schokolade süßigkeit
🍬	candy	bonbon cavities dessert halloween restaurant sweet tooth wrapper süß süßigkeit
🍭	lollipop	lutscher candy dessert food restaurant sweet lolli süßigkeit
🍮	custard	pudding dessert sweet flan nachspeise nachtisch schokolade soße
🍯	honey pot	honigtopf barrel bear food honeypot jar sweet honig süß
🍼	baby bottle	babyflasche babies birth born drink infant milk newborn fläschchen flasche kind milch trinken
🥛	glass of milk	glas milch drink getränk trinken
☕	hot beverage	heißgetränk cafe caffeine chai coffee drink morning steaming tea dampfend getränk heiß kaffee tasse tee trinken
🫖	teapot	teekanne brew drink food pot tea getränk kanne lebensmittel tee brühen teekrug trinken
🍵	teacup without handle	teetasse ohne henkel beverage cup drink oolong tea getränk grüner tee schale
🍶	sake	flasche mit tasse bar beverage bottle cup drink restaurant getränk und trinken
🍾	bottle with popping cork	flasche mit knallendem korken bar drink champagner getränk knallen sekt trinken
🍷	wine glass	weinglas alcohol bar beverage booze club drink drinking drinks restaurant alkohol glas wein
🍸	cocktail glass	cocktailglas alcohol bar booze club drink drinking drinks mad martini men
🍹	tropical drink	cocktail alcohol bar booze club drinking drinks drunk mai party tai tropics exotisches getränk
🍺	beer mug	bierkrug alcohol ale bar booze drink drinking drinks octoberfest oktoberfest pint stein summer bier krug prost weizenbier
🍻	clinking beer mugs	bierkrüge alcohol bar booze bottoms cheers clink drinking drinks anstoßen bier oktoberfest prosit prost weizen
🥂	clinking glasses	sektgläser celebrate clink drink glass anstoßen feier feiern getränk gläser prost sekt
🥃	tumbler glass	trinkglas liquor scotch shot whiskey whisky bar schnaps
🫗	pouring liquid	flüssigkeit ausgießen accident drink empty glass oops pour spill water ausleeren getränk gießen glas leer missgeschick tropfende verschütten
🥤	cup with straw	becher mit strohhalm drink juice malt soda soft water brause erfrischung saft selters trinken trinkhalm wasser
🧋	bubble tea	boba food milk pearl blase essen getränk lebensmittel milch perle taiwan tee
🧃	beverage box	trinkpäckchen juice straw sweet fruchtsaft getränk obstsaft saft saftpackung
🧉	mate	tee drink getränk
🧊	ice	eiswürfel cold cube iceberg eisberg gefroren kalt kühlen würfel
🥢	chopsticks	essstäbchen hashi jeotgarak kuaizi chinesisches essen japanisches stäbchen
🍽️	fork and knife with plate	teller mit messer und gabel cooking dinner eat geschirr kochen
🍴	fork and knife	messer und gabel breakfast breaky cooking cutlery delicious dinner eat feed food hungry lunch restaurant yum yummy abendessen besteck essen frühstück geschirr hunger lecker mittagessen
🥄	spoon	löffel eat tableware besteck
🔪	kitchen knife	küchenmesser chef cooking hocho tool weapon messer schneiden
🫙	jar	einmachglas condiment container empty nothing sauce store einweckglas essen gewürzglas leer leerer behälter leeres glas marmeladeglas schraubglas
🏺	amphora	amphore aquarius cooking drink jug tool weapon zodiac gefäß kochen krug sternzeichen tierkreis trinken vase wassermann`],
  ['Travel & Places', `
🌍	globe showing Europe-Africa	globus mit europa und afrika earth world erde weltkugel
🌎	globe showing Americas	globus mit amerika earth world erde nordamerika südamerika weltkugel
🌏	globe showing Asia-Australia	globus mit asien und australien earth world erde weltkugel
🌐	globe with meridians	globus mit meridianen earth internet web world worldwide breitengrad längengrad
🗺️	world map	weltkarte karte landkarte reisen welt
🗾	map of Japan	umriss von karte
🧭	compass	kompass direction magnetic navigation orienteering himmelsrichtung magnetisch orientierung richtung windrose
🏔️	snow-capped mountain	schneebedeckter berg cold gebirge kalt schnee
⛰️	mountain	berg gebirge
🌋	volcano	vulkan eruption mountain nature ausbruch berg lava vulkanausbruch wetter
🗻	mount fuji	mountain nature berg vulkan
🏕️	camping	campen zelt zelten
🏖️	beach with umbrella	strand mit sonnenschirm meer
🏜️	desert	wüste heiß
🏝️	desert island	einsame insel einsam meer palme strand verlassen
🏞️	national park	nationalpark berg fluss natur schutzgebiet
🏟️	stadium	stadion arena
🏛️	classical building	antikes gebäude antik klassizistisch
🏗️	building construction	kran crane bau bauen
🧱	brick	ziegelstein bricks clay mortar wall bauen grenze klinker mauer mauerwerk mörtel wand ziegel ziegelsteine zugemauert
🪨	rock	felsen boulder heavy solid stone tough felsig hart natur schwer stein steinig
🪵	wood	holz log lumber timber baumstamm feuerholz holzig holzscheite lagerfeuer
🛖	hut	hütte home house roundhouse shelter yurt behausung gebäude haus jurte objekt rundhaus schutz
🏘️	houses	wohnhäuser house dorf gebäude haus häuser wohnhaus wohnsiedlung
🏚️	derelict house	verfallenes haus home gebäude heruntergekommen verfallen verlassen verlassenes
🏠	house	haus building country heart home ranch settle simple suburban suburbia where gebäude zuhause
🏡	house with garden	haus mit garten building country heart home ranch settle simple suburban suburbia where baum
🏢	office building	bürogebäude city cubical job hochhaus
🏣	Japanese post office	japanisches postgebäude building japan
🏤	post office	postgebäude building european europa europäisches
🏥	hospital	krankenhaus building doctor medicine ambulanz arzt gebäude krank medizin notaufnahme
🏦	bank	building gebäude geld
🏨	hotel	building gebäude übernachten unterkunft
🏩	love hotel	stundenhotel building gebäude liebe unterkunft
🏪	convenience store	minimarkt 24 building hours einkaufen gebäude geschäft lebensmittel
🏫	school	schule building gebäude schulgebäude
🏬	department store	kaufhaus building einkaufen gebäude geschäft shoppen
🏭	factory	fabrik building fabrikgebäude gebäude
🏯	Japanese castle	japanisches schloss building bauwerk gebäude japan japanisch
🏰	castle	schloss building european bauwerk burg europa europäisch gebäude märchen märchenschloss
💒	wedding	hochzeit chapel hitched nuptials romance herz kirche
🗼	Tokyo tower	fernsehturm tokio
🗽	Statue of Liberty	freiheitsstatue new ny nyc york amerika freiheit
⛪	church	kirche bless chapel christian cross religion christ christentum christlich gebäude kreuz
🕌	mosque	moschee islam masjid muslim religion moslem
🛕	hindu temple	hindutempel gebäude tempel
🕍	synagogue	synagoge jew jewish judaism religion temple jude jüdisch tempel
⛩️	shinto shrine	schrein religion
🕋	kaaba	hajj islam muslim religion umrah moslem
⛲	fountain	springbrunnen brunnen garten park
⛺	tent	zelt camping campingurlaub zeltplatz
🌁	foggy	neblig fog nebel wetter
🌃	night with stars	sternenhimmel star city hochhäuser nacht skyline stadt sterne
🏙️	cityscape	skyline city gebäude großstadt häuser hochhäuser stadt wolkenkratzer
🌄	sunrise over mountains	sonnenaufgang über bergen morning sun berge
🌅	sunrise	sonnenaufgang über dem meer morning nature sun
🌆	cityscape at dusk	abendstimmung in der stadt building city evening landscape sun sunset hochhäuser new york skyline sonnenaufgang sonnenuntergang wolkenkratzer
🌇	sunset	sonnenuntergang in der stadt building dusk sun großstadt hochhäuser morgenrot sonnenaufgang wolkenkratzer
🌉	bridge at night	brücke vor nachthimmel golden gate nacht nachts
♨️	hot springs	heiße quellen hotsprings steaming dampf dampfend heiß quelle
🎠	carousel horse	karussellpferd entertainment karussell pferd reiten
🛝	playground slide	spielplatzrutsche amusement park play playing sliding theme rutschbahn rutsche spielen spielplatz vergnügungspark
🎡	ferris wheel	riesenrad amusement park theme freizeitpark rad volksfest
🎢	roller coaster	achterbahn amusement park theme freizeitpark volksfest
💈	barber pole	barbershop säule cut fresh haircut shave friseur herrenfriseur
🎪	circus tent	zirkuszelt unterhaltung zelt zirkus
🚂	locomotive	dampflokomotive caboose engine railway steam train trains travel bahn dampf dampflok fahrzeug lokomotive schiene zug
🚃	railway car	eisenbahnwagen electric train tram travel trolleybus fahrzeug straßenbahn straßenbahnwagen wagen waggon wagon zug
🚄	high-speed train	hochgeschwindigkeitszug mit spitzer nase railway shinkansen ice tgv zug
🚅	bullet train	hochgeschwindigkeitszug high speed nose railway shinkansen travel bahn japan zug
🚆	train	zug arrived choo railway bahn eisenbahn ice
🚇	metro	u bahn subway travel
🚈	light rail	s bahn arrived monorail railway ice zug
🚉	station	bahnhof railway train bahn zug
🚊	tram	straßenbahn trolleybus verkehrsmittel
🚝	monorail	einschienenbahn vehicle bahn magnetschwebebahn
🚞	mountain railway	bergbahn car trip bahn bimmelbahn zug
🚋	tram car	straßenbahnwagen bus trolley trolleybus straßenbahn tramwagen transport verkehrsmittel waggon
🚌	bus	school vehicle fahrzeug schulbus
🚍	oncoming bus	von vorne cars verkehrsmittel vorderansicht
🚎	trolleybus	oberleitungsbus bus tram trolley straßenbahn
🚐	minibus	kleinbus bus drive van vehicle fahrzeug
🚑	ambulance	krankenwagen emergency vehicle ambulanz notfall
🚒	fire engine	feuerwehrauto truck brand löschfahrzeug
🚓	police car	polizeiwagen 5 0 cops patrol polizei streifenwagen
🚔	oncoming police car	polizeiwagen von vorne polizei streifenwagen vorderansicht
🚕	taxi	cab cabbie car drive vehicle yellow auto fahrzeug
🚖	oncoming taxi	von vorne cab cabbie cars drove hail yellow auto fahren gelb vorderansicht
🚗	automobile	auto car driving vehicle fahren fahrzeug rot verkehr
🚘	oncoming automobile	auto von vorne car cars drove vehicle automobil fahrzeug rot vorderansicht
🚙	sport utility vehicle	wohnmobil car drive recreational sportutility auto blau fahren verreisen
🛻	pickup truck	pick up automobile car flatbed transportation auto fahren fahrzeug laster lastwagen lieferwagen lkw transport
🚚	delivery truck	lieferwagen car drive vehicle lastwagen lkw
🚛	articulated lorry	sattelzug car drive move semi truck vehicle lastwagen lkw umziehen ziehen um
🚜	tractor	traktor vehicle bauernhof landwirtschaft trecker
🏎️	racing car	rennauto zoom autorennen
🏍️	motorcycle	motorrad racing moped motorrennen
🛵	motor scooter	motorroller motoroller roller vespa
🦽	manual wheelchair	manueller rollstuhl accessibility barrierefreiheit behinderung
🦼	motorized wheelchair	elektrischer rollstuhl accessibility barrierefreiheit behinderung
🛺	auto rickshaw	autorikscha tuk fahrzeug
🚲	bicycle	fahrrad bike class cycle cycling cyclist gang ride spin spinning bmx rad radeln radler
🛴	kick scooter	tretroller roller
🛹	skateboard	board skate skater wheels brett räder fahren skaten
🛼	roller skate	rollschuh blades skates sport rollen rollerskate laufen schuh
🚏	bus stop	bushaltestelle busstop haltestelle
🛣️	motorway	autobahn highway road schnellstraße
🛤️	railway track	bahngleis train bahn gleise schienen
🛢️	oil drum	ölfass fass öl
⛽	fuel pump	tanksäule diesel fuelpump gas gasoline station benzin tanke tanken tankstelle
🛞	wheel	autorad car circle tire turn vehicle autoreifen drehen rad reifen mit felgen rotieren
🚨	police car light	polizeilicht alarm alert beacon emergency revolving siren polizei sirene
🚥	horizontal traffic light	horizontale verkehrsampel intersection signal stop stoplight ampel vertikal
🚦	vertical traffic light	vertikale verkehrsampel drove intersection signal stop stoplight ampel horizontal
🛑	stop sign	stoppschild octagonal achteckig schild stopp
🚧	construction	baustellenabsperrung barrier baustelle baustellenschild schild
⚓	anchor	anker ship tool hafen meer
🛟	ring buoy	rettungsring float life lifesaver preserver rescue safety save saver swim leben retten lebensretter rettung schwimmring sicherheit
⛵	sailboat	segelboot boat resort sailing sea yacht boot
🛶	canoe	kanu boat boot wassersport
🚤	speedboat	schnellboot billionaire boat lake luxury millionaire summer travel boot luxus see sommer wasser yacht
🛳️	passenger ship	passagierschiff aida rundreise schiff seereise traumschiff
⛴️	ferry	fähre boat passenger schiff
🛥️	motor boat	motorboot motorboat boot schiff
🚢	ship	schiff boat passenger travel dampfer kreuzfahrtschiff traumschiff
✈️	airplane	flugzeug aeroplane fly flying jet plane travel flieger
🛩️	small airplane	kleines flugzeug aeroplane plane klein privatjet
🛫	airplane departure	abflug aeroplane check in departures plane fliegen flughafen flugzeug start eines flugzeugs
🛬	airplane arrival	landung eines flugzeugs aeroplane arrivals arriving landing plane ankunft flieger flughafen flugzeug landen
🪂	parachute	fallschirm hang glide parasail skydive fallschirmspringen paragliding skydiving sport
💺	seat	sitzplatz chair bus flugzeug sitz zug
🚁	helicopter	hubschrauber copter roflcopter travel vehicle fliegen helikopter reisen
🚟	suspension railway	schwebebahn hängebahn
🚠	mountain cableway	bergschwebebahn cable gondola lift ski schwebebahn
🚡	aerial tramway	bergseilbahn cable car gondola ropeway gondel seilbahn
🛰️	satellite	satellit space sputnik weltraum
🚀	rocket	rakete launch rockets space travel all weltraum
🛸	flying saucer	fliegende untertasse aliens extra terrestrial ufo alien außerirdisch
🛎️	bellhop bell	rezeptionsklingel hotel klingel
🧳	luggage	gepäck bag packing roller suitcase travel ballast hartschalenkoffer koffer reise trolley tasche
⌛	hourglass done	sanduhr sand time timer prozess vorgang läuft zeit
⏳	hourglass not done	laufende sanduhr flowing hours sand timer waiting yolo prozess vorgang läuft
⌚	watch	armbanduhr clock time uhr zeit
⏰	alarm clock	wecker hours hrs late time waiting uhr uhrzeit zeit
⏱️	stopwatch	stoppuhr clock time uhr zeit
⏲️	timer clock	zeitschaltuhr uhr
🕰️	mantelpiece clock	kaminuhr time tick tack uhr
🕛	twelve o’clock	ziffernblatt 12 00 uhr time 0 mittag mitternacht zwölf
🕧	twelve-thirty	12 30 uhr clock time 00 halb eins zeit ziffernblatt
🕐	one o’clock	1 00 uhr time 01 13 punkt eins zeit ziffernblatt
🕜	one-thirty	1 30 uhr clock time halb zwei ziffernblatt
🕑	two o’clock	2 00 uhr time zeit ziffernblatt
🕝	two-thirty	2 30 uhr clock time halb drei zeit ziffernblatt
🕒	three o’clock	3 00 uhr time zeit ziffernblatt
🕞	three-thirty	3 30 uhr clock time halb vier ziffernblatt
🕓	four o’clock	4 00 uhr time zeit ziffernblatt
🕟	four-thirty	4 30 uhr clock time 04 16 halb fünf zeit ziffernblatt
🕔	five o’clock	5 00 uhr time 05 17 punkt fünf zeit ziffernblatt
🕠	five-thirty	5 30 uhr clock time 05 17 halb sechs ziffernblatt
🕕	six o’clock	6 00 uhr time zeit ziffernblatt
🕡	six-thirty	6 30 uhr clock halb sieben ziffernblatt
🕖	seven o’clock	7 00 uhr 0 ziffernblatt
🕢	seven-thirty	7 30 uhr clock halb acht zeit ziffernblatt
🕗	eight o’clock	8 00 uhr time um zeit ziffernblatt
🕣	eight-thirty	8 30 uhr clock time halb neun ziffernblatt
🕘	nine o’clock	9 00 uhr time zeit ziffernblatt
🕤	nine-thirty	9 30 uhr clock time halb zehn zeit ziffernblatt
🕙	ten o’clock	10 00 uhr 0 zeit ziffernblatt
🕥	ten-thirty	10 30 uhr clock time halb elf ziffernblatt
🕚	eleven o’clock	11 00 uhr time zeit ziffernblatt
🕦	eleven-thirty	11 30 uhr clock time halb zwölf zeit ziffernblatt
🌑	new moon	neumond dark space mond
🌒	waxing crescent moon	erstes mondviertel dreams space mond zunehmend
🌓	first quarter moon	zunehmender halbmond space mond zunehmend
🌔	waxing gibbous moon	zweites mondviertel space mond zunehmend
🌕	full moon	vollmond space mond
🌖	waning gibbous moon	drittes mondviertel space abnehmend mond
🌗	last quarter moon	abnehmender halbmond space abnehmend
🌘	waning crescent moon	letztes mondviertel space abnehmend mond nacht
🌙	crescent moon	mondsichel ramadan space mond nacht
🌚	new moon face	neumond mit gesicht space mond mondgesicht
🌛	first quarter moon face	mondsichel mit gesicht links space mond weltall
🌜	last quarter moon face	mondsichel mit gesicht rechts dreams nacht
🌡️	thermometer	weather temperatur wetter
☀️	sun	sonne bright rays space sunny weather sonnenstrahlen sonnig strahlen wetter
🌝	full moon face	vollmond mit gesicht bright
🌞	sun with face	sonne mit gesicht beach bright day heat shine sunny sunshine weather sonnengesicht sonnenschein
🪐	ringed planet	ringplanet saturn saturnine gasplanet himmelskörper
⭐	star	weißer mittelgroßer stern astronomy medium stars white astronomie gelber himmel
🌟	glowing star	funkelnder stern glittery glow night shining sparkle win funkeln glitzern
🌠	shooting star	sternschnuppe falling night space himmel
🌌	milky way	milchstraße space galaxie universum
☁️	cloud	wolke weather wetter wolkig
⛅	sun behind cloud	sonne hinter wolke cloudy weather wolkig
⛈️	cloud with lightning and rain	wolke mit blitz und regen thunder thunderstorm gewitter wetter wolkig
🌤️	sun behind small cloud	sonne hinter kleiner wolke weather bewölkt kleine wetter
🌥️	sun behind large cloud	sonne hinter großer wolke weather bewölkt große wetter
🌦️	sun behind rain cloud	sonne hinter regenwolke weather wetter
🌧️	cloud with rain	wolke mit regen weather regenwolke wetter
🌨️	cloud with snow	wolke mit schnee cold weather kalt wetter
🌩️	cloud with lightning	wolke mit blitz weather gewitter wetter
🌪️	tornado	wirbelsturm cloud weather whirlwind wetter
🌫️	fog	nebel cloud weather neblig wetter
🌬️	wind face	blow cloud wetter windig
🌀	cyclone	wirbel dizzy hurricane twister typhoon weather spirale wirbelsturm
🌈	rainbow	regenbogen gay genderqueer glbt glbtq lesbian lgbt lgbtq lgbtqia nature pride queer rain trans transgender weather wetter
🌂	closed umbrella	geschlossener regenschirm clothing rain regen
☂️	umbrella	regenschirm clothing rain bekleidung regen wetter
☔	umbrella with rain drops	regenschirm im regen clothing drop weather
⛱️	umbrella on ground	aufgestellter sonnenschirm rain sun aufgestellt strand
⚡	high voltage	hochspannung danger electric electricity lightning nature thunder thunderbolt zap blitz elektrizität gefahr gewitter hochspannungszeichen strom
❄️	snowflake	schneeflocke cold snow weather flocke kalt schnee schneien wetter winter
☃️	snowman	schneemann im schnee cold man snow
⛄	snowman without snow	schneemann ohne schneeflocken cold man kalt schnee winter
☄️	comet	komet space weltall
🔥	fire	feuer af burn flame hot lit litaf tool brennen flamme heiß
💧	droplet	tropfen cold comic drop nature sad sweat tear water weather schweiß träne wasser wassertropfen
🌊	water wave	welle nature ocean surf surfer surfing meer`],
  ['Activities', `
🎃	jack-o-lantern	halloweenkürbis celebration halloween pumpkin herbst kürbis kürbislaterne
🎄	Christmas tree	weihnachtsbaum celebration baum tanne weihnachten
🎆	fireworks	feuerwerk boom celebration entertainment yolo silvester
🎇	sparkler	wunderkerze boom celebration fireworks sparkle feiern feuerwerk party
🧨	firecracker	feuerwerkskörper dynamite explosive fire fireworks light pop popping spark dynamit explosion explosiv feuer feuerwerk funken knall knallen knaller kracher silvester sprengen sprengstoff zündstoff
✨	sparkles	funkelnde sterne magic sparkle star funkel funkeln
🎈	balloon	luftballon birthday celebrate celebration ballon feier geburtstag
🎉	party popper	konfettibombe awesome birthday celebrate celebration excited hooray tada woohoo böller feier juhu knaller konfetti super yay
🎊	confetti ball	konfettiball celebrate celebration party woohoo feier konfetti
🎋	tanabata tree	baum banner celebration japanese fest japan sternenfest zettel
🎍	pine decoration	piniendekoration bamboo celebration japanese plant japan neujahrsfest
🎎	Japanese dolls	japanische puppen celebration doll festival puppenfest japan
🎏	carp streamer	traditionelle japanische windsäcke celebration feier karpfen
🎐	wind chime	japanisches windspiel bell celebration bimmel feier glocke
🎑	moon viewing ceremony	traditionelles mondfest celebration japan mond
🧧	red envelope	roter umschlag gift good hóngbāo lai luck money see geld geschenk glück hong bao hongbao
🎀	ribbon	pinke schleife celebration feier geschenk pink rosa
🎁	wrapped gift	geschenk birthday bow box celebration christmas present surprise feier geburtstag schachtel schleife überraschung verpackt weihnachten
🎗️	reminder ribbon	gedenkschleife celebration schleife
🎟️	admission tickets	eintrittskarten ticket billet eintrittskarte
🎫	ticket	admission stub konzert unterhaltung
🎖️	military medal	militärorden award celebration orden
🏆	trophy	pokal champion champs prize slay sport victory win winning bundesliga gewinnen preis sieger trophäe
🏅	sports medal	sportmedaille award gold winner gewinn goldmedaille medaille
🥇	1st place medal	goldmedaille first gold erster gewinn medaille 1 platz
🥈	2nd place medal	silbermedaille second silver medaille 2 platz zweiter
🥉	3rd place medal	bronzemedaille bronze third dritter medaille 3 platz
⚽	soccer ball	fußball football futbol sport bundesliga messi
⚾	baseball	ball sport
🥎	softball	ball glove sports underarm baseball handschuh sport unterarm werfen
🏀	basketball	ball hoop sport korb
🏐	volleyball	ball game sport
🏈	american football	ball bowl sport super amerika
🏉	rugby football	rugbyball ball sport
🎾	tennis	tennisball ball racquet sport
🥏	flying disc	frisbee ultimate disk fliegende untertasse scheibe
🎳	bowling	ball game sport strike bowlingkugel kugel spiel
🏏	cricket game	kricket ball bat schläger
🏑	field hockey	feldhockey ball game stick schläger
🏒	ice hockey	eishockey game puck stick schläger und
🥍	lacrosse	ball goal sports stick schläger sport stock tor
🏓	ping pong	tischtennis ball bat game paddle pingpong table tennis schläger spiel sport
🏸	badminton	birdie game racquet shuttlecock federball schläger
🥊	boxing glove	boxhandschuh boxen handschuh sport
🥋	martial arts uniform	kampfsportanzug judo karate taekwondo kampfkunst kampfsport
🥅	goal net	tor fußball netz sport
⛳	flag in hole	golffahne golf sport golfplatz
⛸️	ice skate	schlittschuh skating eislauf
🎣	fishing pole	angel mit fisch entertainment fish sport angeln entspannung
🤿	diving mask	tauchmaske scuba snorkeling schnorcheln schwimmen sport sporttauchen tauchen
🎽	running shirt	laufshirt athletics sash laufen mit schärpe sport
🎿	skis	ski snow sport und stöcke
🛷	sled	schlitten luge sledge sleigh snow toboggan rodel rodeln schnee
🥌	curling stone	curlingstein game rock spiel sport stein
🎯	bullseye	darts bull dart direct entertainment game hit target pfeil spiel volltreffer zielscheibe
🪀	yo-yo	jo jo fluctuate toy spielzeug
🪁	kite	drachen fly soar fliegen hochfliegen steigen wind
🔫	water pistol	wasserpistole gun handgun revolver tool weapon pistole waffe
🎱	pool 8 ball	billardkugel 8ball billiard eight game billard kugel schwarz spiel
🔮	crystal ball	kristallkugel fairy fairytale fantasy fortune future magic tale tool wahrsager zukunft
🪄	magic wand	zauberstab magician witch wizard abrakadabra hexe hexer magie magisch wunder zauberei zauberer zauberin zaubern
🎮	video game	gamepad controller entertainment gaming unterhaltung videospiel
🕹️	joystick	game video videogame gaming videospiel
🎰	slot machine	spielautomat casino gamble gambling game slots glücksspiel spiel
🎲	game die	spielwürfel dice entertainment casino spiel unterhaltung würfel würfeln zufall
🧩	puzzle piece	puzzleteil clue interlocking jigsaw bestandteile hinweise hobby passen puzzeln puzzlestück puzzleteile spiel teile zusammenpassen zusammensetzen
🧸	teddy bear	teddybär plaything plush stuffed toy bär kuscheltier plüschteddy plüschtier spielwaren spielzeug stoffbär stofftier
🪅	piñata	candy celebrate celebration cinco de festive mayo party pinada pinata feier hau drauf mexikanisch mexiko objekt süß süßigkeiten
🪩	mirror ball	discokugel dance disco glitter party lichtreflexe spiegel spiegelkugel tanz tanzen
🪆	nesting dolls	matroschka babooshka baboushka babushka doll matryoshka russia babuschka matrioschka matrjoschka puppe russland spielzeug
♠️	spade suit	pik card game karten kartenspiel
♥️	heart suit	herz card emotion game hearts kartenspiel
♦️	diamond suit	karo card game kartenspiel
♣️	club suit	kreuz card clubs game kartenspiel
♟️	chess pawn	bauer schach dupe expendable
🃏	joker	jokerkarte card game wildcard spielkarte
🀄	mahjong red dragon	stein game roter drache spiel
🎴	flower playing cards	japanische blumenkarte card game japanese blume hanafuda japan karte
🎭	performing arts	masken actor actress art entertainment mask theater theatre thespian kunst unterhaltung
🖼️	framed picture	gerahmtes bild art frame museum painting gemälde kunst malen rahmen zeichnen zeichnung
🎨	artist palette	mischpalette art artsy arty colorful creative entertainment museum painter painting farben kunst künstler
🧵	thread	faden needle sewing spool string nadel nähen nähfaden nähgarn rolle spule zwirn
🪡	sewing needle	nähnadel embroidery sew stitches sutures tailoring thread einfädeln faden nadel und nähen nähte schneidern stiche sticken
🧶	yarn	wollknäuel ball crochet knit garn häkeln spinnen stricken wolle zwirn
🪢	knot	knoten cord rope tangled tie twine twist achterknoten binden schnur schnürsenkel seemansknoten segelboot segeln seil verknoten zusammendrehen`],
  ['Objects', `
👓	glasses	brille clothing eye eyeglasses eyewear accessoire
🕶️	sunglasses	sonnenbrille dark eye eyewear glasses augen brille dunkel
🥽	goggles	schutzbrille dive eye protection scuba swimming welding augenschutz brille schweißen schweißerbrille schwimmen tauchen taucherbrille
🥼	lab coat	laborkittel clothes doctor dr experiment jacket scientist white arzt arztkittel doc doktor kleidung kleidungsstück labormantel weiße jacke weißer mantel wissenschaftler
🦺	safety vest	sicherheitsweste emergency kleidung notfall sicherheit weste
👔	necktie	hemd mit krawatte clothing employed serious shirt tie kleidung kragen schlips
👕	t-shirt	blue casual clothes clothing collar dressed shopping tshirt weekend kleidung
👖	jeans	blue casual clothes clothing denim dressed pants shopping trousers weekend hose kleidung
🧣	scarf	schal bundle cold neck up hals kalt kleidung warm anziehen
🧤	gloves	handschuhe hand handschuh
🧥	coat	mantel brr bundle cold jacket up jacke kalt kleidung warm anziehen
🧦	socks	socken stocking strumpf strümpfe
👗	dress	kleid clothes clothing dressed fancy shopping kleidung
👘	kimono	clothing comfortable japanisch kleid kleidung
🥻	sari	clothing dress kleid kleidung
🩱	one-piece swimsuit	einteiliger badeanzug bathing suit kleidung
🩲	briefs	slip bathing one piece suit swimsuit underwear badeanzug einteiler kleidung unterwäsche
🩳	shorts	bathing pants suit swimsuit underwear badebekleidung badehose boxershorts kleidung schwimmshorts
👙	bikini	bathing beach clothing pool suit swim badeanzug kleidung
👚	woman’s clothes	bluse blouse clothing collar dress dressed lady shirt shopping damenmode kleidung oberbekleidung
🪭	folding hand fan	faltfächer clack clap cool cooling dance flirt flutter hot shy abkühlung fächer flirten heiß kühlen luft zufächeln schüchtern spanisch tanz warm
👛	purse	geldbörse clothes clothing coin dress fancy handbag shopping accessoire brieftasche münzen portemonnaie
👜	handbag	handtasche bag clothes clothing dress lady purse shopping accessoire einkaufen tasche
👝	clutch bag	clothes clothing dress handbag pouch purse accessoire beutel handtasche kulturbeutel tasche waschtasche
🛍️	shopping bags	einkaufstüten bag hotel einkaufen shoppen tasche tüte
🎒	backpack	schulranzen backpacking bag bookbag education rucksack satchel school ranzen schule tornister
🩴	thong sandal	zehensandale beach flip flop sandals shoe thongs zōri badelatschen flipflops latschen sandalen schuh strandschuh zehensandalen
👞	man’s shoe	herrenschuh brown clothes clothing feet foot kick shoes shopping gehen herren schuh
👟	running shoe	sportschuh athletic clothes clothing fast kick shoes shopping sneaker tennis laufen rennen schuh sportlich turnschuh
🥾	hiking boot	wanderstiefel backpacking brown camping outdoors shoe brauner schuh campen kleidungsstück outdoor rucksacktour stiefel wandern wanderung
🥿	flat shoe	flacher schuh ballet comfy flats slip on slipper ballerina pumps bequem frauenschuh kleidungsstück
👠	high-heeled shoe	stöckelschuh clothes clothing dress fashion heel heels shoes shopping stiletto woman absatz absatzschuh damen elegant highheels pumps rot schuh vornehm
👡	woman’s sandal	damensandale clothing shoe damen sandale schuh
🩰	ballet shoes	ballettschuhe dance ballett kleidung schuhe tanz
👢	woman’s boot	damenstiefel clothes clothing dress shoe shoes shopping damen schuh stiefel
🪮	hair pick	haarkamm afro comb groom haare kamm kämmen
👑	crown	krone clothing family king medieval queen royal royalty win könig königin kopfbedeckung majestät
👒	woman’s hat	damenhut clothes clothing garden hats party mit schleife hut kleidung kopfbedeckung
🎩	top hat	zylinder clothes clothing fancy formal magic tophat hut kopfbedeckung unterhaltung zauberer zylinderhut
🎓	graduation cap	doktorhut celebration clothing education hat scholar abschlussfeier diplom
🧢	billed cap	baseballmütze baseball bent dad hat kappe mütze baseballkappe schirmkappe
🪖	military helmet	militärhelm army soldier war warrior armee heer helm kämpfer kämpferin krieg militär schutzhelm soldat soldatin
⛑️	rescue worker’s helmet	rettungshelm aid cross face hat bergen erste hilfe helm mit weißem kreuz retten roter sanitäter
📿	prayer beads	gebetskette clothing necklace religion beten gebet kette rosenkranz
💄	lipstick	lippenstift cosmetics date makeup kosmetik make up rot schminke
💍	ring	diamond engaged engagement married romance shiny sparkling wedding diamantring edelstein schmuck verlobung
💎	gem stone	edelstein diamond engagement jewel money romance wedding diamant
🔇	muted speaker	durchgestrichener lautsprecher mute quiet silent sound leise psst stumm stummgeschaltet
🔈	speaker low volume	lautsprecher mit geringer lautstärke soft sound eingeschaltet ton an
🔉	speaker medium volume	lautsprecher mit mittlerer lautstärke sound einer schallwelle leise mittellaut ton
🔊	speaker high volume	lautsprecher mit hoher lautstärke loud music sound dezibel laut drei schallwellen musik
📢	loudspeaker	lautsprecher address communication loud public sound megafon schallendes
📣	megaphone	megafon cheering sound jubel lautsprecher
📯	postal horn	posthorn post brief e mail
🔔	bell	glocke break church sound ding dong klingeling ton eingeschaltet
🔕	bell with slash	durchgestrichene glocke forbidden mute no not prohibited quiet silent sound kein ton leise ausgeschaltet
🎼	musical score	notenschlüssel music note musik noten partitur violinschlüssel
🎵	musical note	musiknote music sound lied melodie musik
🎶	musical notes	musiknoten music note sound musik noten
🎙️	studio microphone	studiomikrofon mic music mikrofon
🎚️	level slider	schieberegler music musik
🎛️	control knobs	drehregler music bedienknöpfe knöpfe stellknöpfe
🎤	microphone	mikrofon karaoke mic music sing sound singen unterhaltung
🎧	headphone	kopfhörer earbud sound musik unterhaltung
📻	radio	entertainment tbt video musik
🎷	saxophone	saxofon instrument music sax musik musikinstrument
🪗	accordion	akkordeon box concertina instrument music squeeze squeezebox akkordeons harmonika musik musikinstrument quetschkommode quetschkommoden schifferklavier spielen ziehharmonika ziehharmonikas
🎸	guitar	gitarre instrument music strat musik musikinstrument
🎹	musical keyboard	klaviatur instrument music piano klavier musik musikinstrument tastatur tasten
🎺	trumpet	trompete instrument music musik musikinstrument
🎻	violin	geige instrument music musik musikinstrument violine
🪕	banjo	music stringed instrument musik saiteninstrument zupfinstrument
🥁	drum	trommel drumsticks music instrument musik schlägel sticks trommelstöcke
🪘	long drum	afrikanische trommel beat conga instrument rhythm handtrommel musikinstrument rhythmus trommeln
🪇	maracas	cha dance instrument music party percussion rattle shake shaker musik musikinstrument musizieren rassel rasseln tanz tanzen
🪈	flute	flöte band fife flautist instrument marching music orchestra piccolo pipe recorder woodwind blaskapelle holzblasinstrument musik musikinstrument musizieren orchester spielmannszug
🪉	harp	harfe cupid instrument love music orchestra amor cupido liebe musik orchester
📱	mobile phone	mobiltelefon cell communication telephone handy iphone smartphone telefonieren
📲	mobile phone with arrow	mobiltelefon mit pfeil build call cell communication receive telephone anruf anrufen handy iphone kommunikation whatsapp
☎️	telephone	telefon phone anruf anrufen festnetz
📞	telephone receiver	telefonhörer communication phone voip anrufen hörer kommunikation telefon
📟	pager	communication kommunikation piepser
📠	fax machine	faxgerät communication kommunikation
🔋	battery	batterie akku
🪫	low battery	schwache batterie drained electronic energy power akku fast leer aufladen elektronik ladestand niedriger akkustand schwacher
🔌	electric plug	netzstecker electricity stecker stromstecker
💻	laptop	computer office pc personal bildschirm computermonitor monitor notebook
🖥️	desktop computer	desktopcomputer monitor bildschirm imac
🖨️	printer	drucker computer
⌨️	keyboard	tastatur computer
🖱️	computer mouse	computermaus maus
🖲️	trackball	computer
💽	computer disk	minidisc minidisk optical md
💾	floppy disk	diskette computer datenträger
💿	optical disk	cd blu ray computer dvd
📀	dvd	blu ray cd computer disk optical
🧮	abacus	abakus calculation calculator abaki abakusse berechnung kalkulation mathe mathematik rechenhilfe rechenrahmen rechenschieber rechnen zählen zählrahmen
🎥	movie camera	filmkamera bollywood cinema film hollywood record kino unterhaltung
🎞️	film frames	filmstreifen cinema movie filmband kino
📽️	film projector	filmprojektor cinema movie video kino unterhaltung
🎬	clapper board	filmklappe action movie film klappe unterhaltung
📺	television	fernseher tv video fernsehen film
📷	camera	fotoapparat photo selfie snap tbt trip video fotos kamera
📸	camera with flash	fotoapparat mit blitz video
📹	video camera	videokamera camcorder tbt filmen videos
📼	videocassette	videokassette old school tape vcr vhs video
🔍	magnifying glass tilted left	lupe nach links lab pointing science search tool suche vergrößerungsglas
🔎	magnifying glass tilted right	lupe nach rechts contact lab pointing science search tool suche vergrößerungsglas
🕯️	candle	kerze light licht
💡	light bulb	glühbirne comic electric idea hell idee lampe licht
🔦	flashlight	taschenlampe electric light tool torch lampe licht
🏮	red paper lantern	rote papierlaterne bar light restaurant izakaya japanische laterne japanisches lokal
🪔	diya lamp	öllampe light oil lampe öl
📔	notebook with decorative cover	notizbuch mit dekorativem einband book decorated education school writing
📕	closed book	geschlossenes buch education geschlossen
📖	open book	offenes buch education fantasy knowledge library novels reading bibliothek blättern geöffnet lernen lesen offen seite
📗	green book	grünes buch education fantasy library reading grün lesen
📘	blue book	blaues buch education fantasy library reading blau
📙	orange book	orangefarbenes buch education fantasy library reading orangefarben
📚	books	bücherstapel book education fantasy knowledge library novels reading school study bücher fantasie lesen roman
📓	notebook	notizbuch notizen
📒	ledger	spiralblock notebook notizblock
📃	page with curl	teilweise eingerolltes blatt document paper dokument papier seite
📜	scroll	schriftrolle paper papier
📄	page facing up	vorderseite eines blattes document paper dokument papier seite
📰	newspaper	zeitung communication news paper medien nachrichten presse
🗞️	rolled-up newspaper	zusammengerollte zeitung news paper zusammengerollt
📑	bookmark tabs	pagemarker mark marker notizen
🔖	bookmark	lesezeichen mark etikett lesen
🏷️	label	etikett tag marke
💰	money bag	geldsack bank bet billion cash cost dollar gold million moneybag paid paying pot rich win geld moneten reich sack
🪙	coin	münze dollar euro gold metal money rich silver treasure bezahlen geld goldesel metall reich schatz silber sparen
💴	yen banknote	bank bill currency money note geld geldschein
💵	dollar banknote	bank bill currency money note geld geldschein währung
💶	euro banknote	100 bank bill currency money note rich euroschein geld geldschein
💷	pound banknote	pfund bank bill billion cash currency money note pounds geld geldschein
💸	money with wings	geldschein mit flügeln bank banknote bill billion cash dollar fly million note pay euro geld knete moneten
💳	credit card	kreditkarte bank cash charge money pay bankkarte ec karte geldkarte guthaben
🧾	receipt	beleg accounting bookkeeping evidence invoice proof abrechnung aufstellung blatt buchhalter buchhaltung quittung rechnung rechnungswesen schriftstück
💹	chart increasing with yen	steigende kurve mit zeichen bank currency graph growth market money rise trend upward diagramm markt steigender
✉️	envelope	briefumschlag e mail email letter brief
📧	e-mail	email letter brief symbol post
📨	incoming envelope	eingehender briefumschlag delivering e mail email letter receive sent empfangen umschlag
📩	envelope with arrow	umschlag mit pfeil communication down e mail email letter outgoing send sent gesendet
📤	outbox tray	postausgang box email letter mail sent ablage e
📥	inbox tray	posteingang box email letter mail receive zero ablage e
📦	package	paket box communication delivery parcel shipping päckchen
📫	closed mailbox with raised flag	geschlossener briefkasten mit post communication mail postbox e geschlossen
📪	closed mailbox with lowered flag	geschlossener briefkasten ohne post mail postbox geschlossen keine e
📬	open mailbox with raised flag	offener briefkasten mit post mail postbox e offen
📭	open mailbox with lowered flag	offener briefkasten ohne post mail postbox keine e offen
📮	postbox	briefkasten mail mailbox brief post
🗳️	ballot box with ballot	urne mit wahlzettel wahlen
✏️	pencil	bleistift stift
✒️	black nib	schwarzer federhalter pen füller schwarz stift
🖋️	fountain pen	füllhalter füller füllfedehalter füllfederhalter schreiben stift
🖊️	pen	kugelschreiber ballpoint stift
🖌️	paintbrush	pinsel painting kunst malen
🖍️	crayon	wachsmalstift buntstift filzstift
📝	memo	papier und bleistift communication media notes pencil kurzmitteilung nachricht notiz schreibblock schreiben
💼	briefcase	aktentasche office tasche
📁	file folder	ordner akten büro dokument geschlossen
📂	open file folder	geöffneter ordner dokument offen
🗂️	card index dividers	karteireiter akten büro büroausstattung büromaterial karteibahnen karteikarten
📅	calendar	kalender date datum kalenderblatt
📆	tear-off calendar	abreißkalender datum kalender termin
🗒️	spiral notepad	notizblock note pad block notiz papier
🗓️	spiral calendar	spiralkalender pad kalender
📇	card index	rotationskartei old rolodex school visitenkarten
📈	chart increasing	aufwärtstrend data graph growth right trend up upward diagramm kurve steigend
📉	chart decreasing	abwärtstrend data down downward graph negative trend diagramm fallend kurve
📊	bar chart	balkendiagramm data graph balken diagramm
📋	clipboard	klemmbrett do list notes clpboard zwischenablage
📌	pushpin	reißzwecke collage pin anpinnen
📍	round pushpin	stecknadel location map pin anpinnen reißzwecke rund runde
📎	paperclip	büroklammer
🖇️	linked paperclips	verhakte büroklammern link paperclip büroklammer verhakt
📏	straight ruler	lineal angle edge math straightedge
📐	triangular ruler	dreieckiges lineal angle math rule set slide triangle geodreieck
✂️	scissors	schere cut cutting paper tool schneiden schnipp
🗃️	card file box	karteikasten büroausstattung büromaterial
🗄️	file cabinet	aktenschrank filing paper ablage archiv schublade
🗑️	wastebasket	papierkorb can garbage trash waste abfalleimer
🔒	locked	geschlossenes schloss closed lock private datenschutz geschlossen sicherheit
🔓	unlocked	offenes schloss cracked lock open unlock nicht gesichert offen
🔏	locked with pen	schloss mit füller ink lock nib privacy datenschutz privat sicherheit
🔐	locked with key	schloss mit schlüssel bike closed lock secure datenschutz privat sicherheit
🔑	key	schlüssel keys lock major password unlock passwort schließen
🗝️	old key	alter schlüssel clue lock alt schloss
🔨	hammer	home improvement repairs tool werkzeug
🪓	axe	axt ax chop hatchet split wood beil hacken holz spalten werkzeug
⛏️	pick	pickel hammer mining tool werkzeug
⚒️	hammer and pick	und pickel tool arbeiter werkzeug
🛠️	hammer and wrench	und schraubenschlüssel spanner tool werkzeug
🗡️	dagger	dolch knife weapon schwert waffe
⚔️	crossed swords	gekreuzte schwerter weapon gekreuzt waffe
💣	bomb	bombe boom comic dangerous explosion hot dynamit explodieren
🪃	boomerang	bumerang rebound repercussion weapon aborigines australien schleuder waffe werfen
🏹	bow and arrow	pfeil und bogen archer archery sagittarius tool weapon zodiac
🛡️	shield	schutzschild weapon schild
🪚	carpentry saw	handsäge carpenter cut lumber tool trim holz säge sägen tischler trimmen werkzeug
🔧	wrench	schraubenschlüssel home improvement spanner tool werkzeug
🪛	screwdriver	schraubenzieher flathead handy screw tool schraube schrauben schraubendreher werkzeug
🔩	nut and bolt	mutter und schraube home improvement tool
⚙️	gear	zahnrad cog cogwheel tool werkzeug
🗜️	clamp	schraubzwinge compress tool vice werkzeug
⚖️	balance scale	waage justice libra scales tool weight zodiac gerechtigkeit gewicht werkzeug wiegen
🦯	white cane	blindenstock accessibility blind probing barrierefreiheit behinderung gehstock
🔗	link	linksymbol links kettenglieder verknüpfen verknüpfung verknüpfungssymbol zwei ringe
⛓️‍💥	broken chain	gebrochene kette break breaking cuffs freedom brechen freiheit gebrochen handschellen zerbrechen
⛓️	chains	ketten chain eisen kette
🪝	hook	haken catch crook curve ensnare point selling angelhaken aufhaken aufhängen einhaken hängen metallhaken
🧰	toolbox	werkzeugkasten box chest mechanic red tool handkasten kasten kiste mechaniker rote werkzeug werkzeugkiste werkzeugkoffer
🧲	magnet	attraction horseshoe magnetic negative positive shape u anziehung anziehungskraft hufeisen magnetisch pole positiv negativ form
🪜	ladder	leiter climb rung step hochsteigen holzleiter klettern sprosse stufe
🪏	shovel	schaufel bury dig garden hole plant scoop snow spade graben loch schippe spaten
⚗️	alembic	destillierapparat chemistry tool werkzeug
🧪	test tube	reagenzglas chemist chemistry experiment lab science chemie chemikalie chemiker labor substanz versuche wissenschaft
🧫	petri dish	petrischale bacteria biologist biology culture lab bakterien bakterienkultur biologe biologie biologin kultur labor pipette probe
🧬	dna	biologist evolution gene genetics life biologe biologie biologin dns gen genetik genmanipulation leben
🔬	microscope	mikroskop experiment lab science tool labor untersuchen wissenschaft
🔭	telescope	teleskop contact extraterrestrial science tool himmel
📡	satellite antenna	satellitenschüssel aliens contact dish science antenne sat schüssel satschüssel
💉	syringe	spritze doctor flu medicine needle shot sick tool vaccination arzt impfen impfung injektion kanüle nadel
🩸	drop of blood	blutstropfen bleed donation injury medicine menstruation blutspende flüssigkeit medizin
💊	pill	kapsel doctor drugs medicated medicine pills sick vitamin arznei arzt medizin pille tabletten
🩹	adhesive bandage	heftpflaster pflaster verletzt wunde
🩼	crutch	krücke aid cane disability help hurt injured mobility stick behinderung beinverletzung fußverletzung gehhilfe gehstütze hilfe schmerzen stock verletzt verletzung
🩺	stethoscope	stethoskop doctor heart medicine abhören arzt doktor herz herzschlag medizin untersuchung
🩻	x-ray	röntgenbild bones doctor medical skeleton skull xray durchleuchten knochen medizin radiologie rippen röntgen röntgenstrahlen skelett
🚪	door	tür back closet front eingang geschlossen
🛗	elevator	fahrstuhl accessibility hoist lift aufzug haus symbol transport
🪞	mirror	spiegel makeup reflection reflector speculum holzspiegel reflexion spiegelbild wandspiegel
🪟	window	fenster air frame fresh opening transparent view aussicht durchsichtig fensterrahmen frische luft glas haus lüften öffnung rahmen
🛏️	bed	bett hotel sleep schlafen übernachtung
🛋️	couch and lamp	sofa und lampe hotel
🪑	chair	stuhl seat sit holzstuhl möbel sitzen
🚽	toilet	toilette bathroom klo wc
🪠	plunger	saugglocke cup force plumber poop suction toilet abfluss gummiglocke klempner klo pömpel pümpel sanitär saugglocken toilette verstopft wc werkzeug
🚿	shower	dusche water duschkopf
🛁	bathtub	badewanne bath bad badezimmer dusche
🪤	mouse trap	mausefalle bait cheese lure mousetrap snare anlocken falle käse maus mäusefalle
🪒	razor	rasierer sharp shave klinge rasieren rasiermesser scharf
🧴	lotion bottle	creme moisturizer shampoo sunscreen feuchtigkeitscreme feuchtigkeitsmilch haarwaschmittel körpercreme nachtcreme sonnencreme
🧷	safety pin	sicherheitsnadel diaper punk rock windel
🧹	broom	besen cleaning sweeping witch fegen hexe hexenbesen kehren reinigen sauber machen säubern
🧺	basket	korb farming laundry picnic bauernhof landwirtschaft picknick tragekorb wäsche wäschekorb
🧻	roll of paper	küchenrolle toilet towels hygiene klopapier papierrolle papiertücher toilette toilettenpapier wc papier
🪣	bucket	eimer cask pail vat behälter bottich kübel wassereimer
🧼	soap	seife bar bathing clean cleaning lather soapdish baden putzen reinigen riegel sauber machen säubern schaum schäumen seifenschale seifenstück
🫧	bubbles	blasen bubble burp clean floating pearl soap underwater perlen reinigen schaum schweben seife seifenblasen unter wasser wasserblasen
🪥	toothbrush	zahnbürste bathroom brush clean dental hygiene teeth toiletry badezimmer bürste körperpflege mundhygiene putzen sauber zähne zahnhygiene
🧽	sponge	schwamm absorbing cleaning porous soak absorbieren aufsaugen löchrig porös putzen putzmittel reinigen sauber machen schaum schäumen
🧯	fire extinguisher	feuerlöscher extinguish quench feuer löschen
🛒	shopping cart	einkaufswagen trolley einkaufen
🚬	cigarette	zigarette smoking kippe rauchen rauchersymbol
⚰️	coffin	sarg dead death vampire beerdigung tod tot vampir
🪦	headstone	grabstein cemetery dead grave graveyard memorial rip tomb tombstone friedhof grab tot
⚱️	funeral urn	urne ashes death beerdigung tod tot
🧿	nazar amulet	amulett bead blue charm evil eye talisman blau böser blick glasperle glücksbringer kügelchen perle
🪬	hamsa	amulet fatima fortune guide hand mary miriam palm protect protection amulett auge in offener glückssymbol jüdisch maria muslimisch schutz
🗿	moai	statue face moyai stoneface travel gesicht maske osterinsel
🪧	placard	protestschild card demonstration notice picket plaque protest sign ankündigung bekanntmachung hinweis mahnwache plakat schild
🪪	identification card	ausweis credentials document id license security dokument führerschein karte pass personalausweis plakette reisepass`],
  ['Symbols', `
🏧	ATM sign	symbol geldautomat automated bank cash money teller
🚮	litter in bin sign	symbol papierkorb litterbin abfall müll mülleimer sauberkeit wegschmeißen wegwerfen
🚰	potable water	trinkwasser drinking wasser wasserhahn
♿	wheelchair symbol	rollstuhl access handicap barrierefrei behindertengerecht
🚹	men’s room	herren bathroom lavatory man restroom toilet wc herrentoilette
🚺	women’s room	damen bathroom lavatory restroom toilet wc woman damentoilette
🚻	restroom	toiletten bathroom lavatory toilet wc toilette
🚼	baby symbol	changing wickelraum
🚾	water closet	wc bathroom lavatory restroom toilet toilette
🛂	passport control	passkontrolle pass
🛃	customs	zollkontrolle packing zoll
🛄	baggage claim	gepäckausgabe arrived bags case checked journey packing plane ready travel trip gepäck
🛅	left luggage	gepäckaufbewahrung baggage case locker gepäck schließfach
⚠️	warning	warnung caution achtung dreieck vorsicht warnschild
🚸	children crossing	kinder überqueren die straße child pedestrian traffic queren schild straßenschild vorsicht
⛔	no entry	zutritt verboten do fail forbidden not pass prohibited traffic einbahnstrasse kein keine durchfahrt schild
🚫	prohibited	verboten entry forbidden no not smoke kein zutritt zeichen verbotszeichen
🚳	no bicycles	fahrräder verboten bicycle bike forbidden not prohibited fahhrad fahrrad schild radfahren
🚭	no smoking	rauchverbot forbidden not prohibited smoke rauchen verboten zigarette
🚯	no littering	abfall verboten forbidden litter not prohibited müll zeichen
🚱	non-potable water	kein trinkwasser dry drinking prohibited verboten verschmutzt wasser
🚷	no pedestrians	fußgänger verboten forbidden not pedestrian prohibited schild
📵	no mobile phones	mobiltelefone verboten cell forbidden not phone prohibited telephone handy mobiltelefon verbot
🔞	no one under eighteen	minderjährige verboten 18 age forbidden not prohibited restriction underage erwachsene mindestalter nicht jugendfrei zeichen mit durchgestrichener
☢️	radioactive	radioaktiv sign
☣️	biohazard	biogefährdung sign zeichen
⬆️	up arrow	pfeil nach oben cardinal direction north aufwärts aufwärtspfeil norden
↗️	up-right arrow	pfeil nach rechts oben direction intercardinal northeast nordosten
➡️	right arrow	pfeil nach rechts cardinal direction east osten rechtspfeil
↘️	down-right arrow	pfeil nach rechts unten direction intercardinal southeast südosten
⬇️	down arrow	pfeil nach unten cardinal direction south abwärts abwärtspfeil süden
↙️	down-left arrow	pfeil nach links unten direction intercardinal southwest
⬅️	left arrow	pfeil nach links cardinal direction west linkspfeil westen
↖️	up-left arrow	pfeil nach links oben direction intercardinal northwest nordwesten
↕️	up-down arrow	pfeil nach oben und unten entgegengesetzt
↔️	left-right arrow	pfeil nach links und rechts entgegengesetzt
↩️	right arrow curving left	geschwungener pfeil nach links geschwungen
↪️	left arrow curving right	geschwungener pfeil nach rechts geschwungen umdrehen
⤴️	right arrow curving up	geschwungener pfeil nach oben geschwungen
⤵️	right arrow curving down	geschwungener pfeil nach unten geschwungen
🔃	clockwise vertical arrows	kreisförmige pfeile im uhrzeigersinn arrow refresh reload
🔄	counterclockwise arrows button	pfeile gegen den uhrzeigersinn again anticlockwise arrow deja refresh rewindershins vu kreisförmige
🔙	BACK arrow	pfeil links zurück
🔚	END arrow	pfeil ende zeichen links
🔛	ON! arrow	pfeil mark anschalten ein zeichen einschaltem rechts und links
🔜	SOON arrow	pfeil brb omw bald zeichen rechts
🔝	TOP arrow	pfeil homie up nach oben zeichen
🛐	place of worship	religiöse stätte pray religion kultstätte
⚛️	atom symbol	atomzeichen atheist
🕉️	om	hindu religion hinduismus
✡️	star of David	davidstern jew jewish judaism religion jüdisch
☸️	wheel of dharma	rad buddhist religion buddhismus
☯️	yin yang	und difficult lives religion tao taoist total yinyang daoismus
✝️	latin cross	lateinisches kreuz christ christian religion christentum lateinisch römisch
☦️	orthodox cross	orthodoxes kreuz christian religion christentum
☪️	star and crescent	hilal und stern islam muslim ramadan religion
☮️	peace symbol	friedenszeichen healing peaceful friedensbewegung friedenssymbol
🕎	menorah	menora candelabrum candlestick hanukkah jewish judaism religion leuchter
🔯	dotted six-pointed star	hexagramm mit punkt fortune jewish judaism wahrsager
🪯	khanda	deg fateh khalsa religion sikh sikhism tegh glaube emblem schwert sikhismus
♈	Aries	widder sternzeichen horoscope ram zodiac
♉	Taurus	stier sternzeichen bull horoscope ox zodiac horoskop
♊	Gemini	zwillinge sternzeichen horoscope twins zodiac horoskop zwilling
♋	Cancer	krebs sternzeichen crab horoscope zodiac
♌	Leo	löwe sternzeichen horoscope lion zodiac horoskop
♍	Virgo	jungfrau sternzeichen horoscope zodiac horoskop
♎	Libra	waage sternzeichen balance horoscope justice scales zodiac horoskop
♏	Scorpio	skorpion sternzeichen horoscope scorpion scorpius zodiac horoskop
♐	Sagittarius	schütze sternzeichen archer horoscope zodiac
♑	Capricorn	steinbock sternzeichen goat horoscope zodiac
♒	Aquarius	wassermann sternzeichen bearer horoscope water zodiac
♓	Pisces	fische sternzeichen fish horoscope zodiac horoskop
⛎	Ophiuchus	schlangenträger bearer serpent snake zodiac schlagenträger sternbild
🔀	shuffle tracks button	zufallsmodus arrow crossed gekreuzt pfeile richtung verschlungene nach rechts
🔁	repeat button	wiederholen arrow clockwise im uhrzeigersinn keycap pfeile tastenkappe
🔂	repeat single button	titel wiederholen arrow clockwise once dasselbe einmal im uhrzeigersinn noch pfeile
▶️	play button	wiedergabe arrow right triangle abspielen dreieck pfeil rechts
⏩	fast-forward button	doppelpfeile nach rechts arrow double doppelpfeil überspringen vorwärts weiter
⏭️	next track button	nächster titel arrow scene triangle doppelpfeil dreieck vorwärts weiter
⏯️	play or pause button	wiedergabe oder arrow right triangle dreieck pfeil rechts
◀️	reverse button	pfeil zurück arrow left triangle dreieck links
⏪	fast reverse button	zurückspulen arrow double rewind doppelpfeil doppelpfeile nach links dreieck pfeil vorheriger titel zurück
⏮️	last track button	vorheriger titel arrow previous scene triangle doppelpfeil dreieck pfeil zurück
🔼	upwards button	aufwärts schaltfläche arrow red up nach oben pfeil
⏫	fast up button	doppelpfeile nach oben arrow double aufwärts doppelpfeil doppelt pfeil
🔽	downwards button	abwärts schaltfläche arrow down red nach unten pfeil
⏬	fast down button	doppelpfeile nach unten arrow double doppelpfeil doppelt abwärts pfeil
⏸️	pause button	bar double vertical keycap streifen tastenkappe vertikal
⏹️	stop button	stopp square aufnahme stoppen keycap quadrat tastenkappe
⏺️	record button	aufnehmen circle aufnahme keycap kreis tastenkappe
⏏️	eject button	auswerfen auswurf auswurftaste medien
🎦	cinema	kinosymbol camera film movie filmkamera in blauem quadrat kino unterhaltung
🔅	dim button	taste dimmen brightness low gedimmt helligkeit schwache
🔆	bright button	heller taste brightness light helligkeit starke
📶	antenna bars	balkenförmige signalstärkenanzeige bar cell communication mobile phone signal telephone empfang mobilfunksignal mobiltelefon signalstärke
🛜	wireless	wlan broadband computer connectivity hotspot internet network router smartphone wi fi wifi drahtlos kabellos netzwerk verbindung
📳	vibration mode	vibrationsmodus cell communication mobile phone telephone handy kommunikation mobiltelefon symbol für vibrationsalarm vibrieren
📴	mobile phone off	mobiltelefon aus cell telephone ausschalten handy
♀️	female sign	frauensymbol woman frau weiblich zeichen
♂️	male sign	männersymbol man mann symbol zeichen
⚧️	transgender symbol	für
✖️	multiply	mal cancel multiplication sign x abbrechen multiplikation multiplikationszeichen multiplizieren
➕	plus	addieren mathe pluszeichen
➖	minus	heavy math sign mathe minuszeichen
➗	divide	geteilt durch division heavy math sign divisionszeichen geteiltzeichen mathe
🟰	heavy equals sign	gleichheitszeichen extrafett answer equal equality math gleich gleichheit ist mathematik vergleichszeichen
♾️	infinity	unendlichkeit forever unbounded universal ewig grenzenlos unendlich
‼️	double exclamation mark	doppeltes ausrufezeichen bangbang punctuation doppelt muss rot satzzeichen
⁉️	exclamation question mark	ausrufe und fragezeichen interrobang punctuation ausrufezeichen rot satzzeichen
❓	red question mark	rotes fragezeichen punctuation frage rot satzzeichen warum wieso
❔	white question mark	weißes fragezeichen outlined punctuation frage satzzeichen warum weiß
❕	white exclamation mark	weißes ausrufezeichen outlined punctuation muss satzzeichen weiß
❗	red exclamation mark	rotes ausrufezeichen punctuation rot satzzeichen
〰️	wavy dash	wellenlinie punctuation gewellt linie
💱	currency exchange	geldwechsel bank money geld währung wechsel
💲	heavy dollar sign	dollarzeichen extrafett billion cash charge currency million money pay bezahlen zeichen geld knete moneten teuer usd währung
⚕️	medical symbol	äskulapstab aesculapius medicine staff apotheke arznei asklepiosstab medizin
♻️	recycling symbol	recycle grüne punkt grüner
⚜️	fleur-de-lis	lilie knights
🔱	trident emblem	dreizack anchor poseidon ship tool anker triton
📛	name badge	namensschild schild
🔰	Japanese symbol for beginner	japanisches anfänger zeichen chevron green leaf tool yellow
⭕	hollow red circle	hohler roter kreis heavy large o großer rot
✅	check mark button	weißes häkchen checked checkmark complete completed done fixed tick abgehakt erledigt
☑️	check box with check	abgehaktes kästchen ballot checked done off tick abstimmungsfeld mit häkchen ankreuz feld wahlurne
✔️	check mark	kräftiges häkchen checked checkmark done heavy tick abhaken erledigt fertig haken
❌	cross mark	kreuzzeichen cancel multiplication multiply x abbrechen durchgestrichen mal multiplikation multiplizieren rotes kreuz
❎	cross mark button	angekreuztes kästchen multiplication multiply square x feld kreuz kreuzsymbol im quadrat
➰	curly loop	schleife curl
➿	double curly loop	doppelschleife curl blau rechteck schleife
〽️	part alternation mark	teilalternationszeichen japanisch zeichensetzung
✳️	eight-spoked asterisk	achtzackiger stern achtzackig grün quadrat
✴️	eight-pointed star	achtstrahliger stern
❇️	sparkle	funkeln grün quadrat
©️	copyright	c
®️	registered	trademark r markenzeichen
™️	trade mark	markenzeichen tm trademark
🫟	splatter	spritzer drip holi ink liquid mess paint spill stain farbe fleck klecks tinte
#️⃣	keycap: #	taste
*️⃣	keycap: *	taste
0️⃣	keycap: 0	taste zero null
1️⃣	keycap: 1	taste one eins
2️⃣	keycap: 2	taste two zwei
3️⃣	keycap: 3	taste three drei
4️⃣	keycap: 4	taste four vier
5️⃣	keycap: 5	taste five fünf
6️⃣	keycap: 6	taste six sechs
7️⃣	keycap: 7	taste seven sieben
8️⃣	keycap: 8	taste eight acht
9️⃣	keycap: 9	taste nine neun
🔟	keycap: 10	taste
🔠	input latin uppercase	eingabesymbol lateinische großbuchstaben abcd letters buchstaben eingabe großschreiben lateinisch
🔡	input latin lowercase	eingabesymbol lateinische kleinbuchstaben abcd letters
🔢	input numbers	eingabesymbol zahlen 1234 eingabe symbol ziffern
🔣	input symbols	eingabesymbol sonderzeichen eingabe keycap symbol tastenkappe
🔤	input latin letters	eingabesymbol lateinische buchstaben abc alphabet eingabe lateinisch symbol
🅰️	A button (blood type)	großbuchstabe in rotem quadrat blut blutgruppe negativ positiv
🆎	AB button (blood type)	großbuchstaben in rotem quadrat blut blutgruppe negativ positiv
🅱️	B button (blood type)	großbuchstabe in rotem quadrat blut blutgruppe negativ positiv
🆑	CL button	großbuchstaben in rotem quadrat
🆒	COOL button	wort in blauem quadrat
🆓	FREE button	wort in blauem quadrat
ℹ️	information	buchstabe i in blauem quadrat
🆔	ID button	großbuchstaben in lila quadrat identity
Ⓜ️	circled M	buchstabe in kreis circle eingekreist großbuchstabe
🆕	NEW button	wort in blauem quadrat neu
🆖	NG button	großbuchstaben in blauem quadrat
🅾️	O button (blood type)	großbuchstabe in rotem quadrat 0 blut blutgruppe negativ positiv
🆗	OK button	großbuchstaben in blauem quadrat okay keycap taste tastenkappe
🅿️	P button	großbuchstabe in blauem quadrat parking parken parkplatz taste
🆘	SOS button	zeichen help hilfe
🆙	UP! button	schriftzug im blauen quadrat mark keycap taste tastenkappe
🆚	VS button	schriftzug in orangem quadrat versus gegen taste
🈁	Japanese “here” button	schriftzeichen koko katakana japanisches
🈂️	Japanese “service charge” button	schriftzeichen sa katakana japanisches
🈷️	Japanese “monthly amount” button	schriftzeichen für monatsbetrag ideograph japanisch monatlich mond taste
🈶	Japanese “not free of charge” button	schriftzeichen für nicht gratis ideograph berechnen existieren japanisch taste
🈯	Japanese “reserved” button	schriftzeichen für reserviert ideograph finger japanisches
🉐	Japanese “bargain” button	schriftzeichen für schnäppchen ideograph japanisches vorteil
🈹	Japanese “discount” button	schriftzeichen für rabatt ideograph japanisches teilen
🈚	Japanese “free of charge” button	schriftzeichen für gratis ideograph japanisches verhandlung
🈲	Japanese “prohibited” button	schriftzeichen für verbieten ideograph japanisches kanji
🉑	Japanese “acceptable” button	schriftzeichen für akzeptieren ideograph japanisch
🈸	Japanese “application” button	schriftzeichen für anwenden ideograph chinesisches japanisches
🈴	Japanese “passing grade” button	schriftzeichen für note zum bestehen ideograph bestanden chinesisches japanisches zusammen
🈳	Japanese “vacancy” button	schriftzeichen für zimmer frei ideograph chinesisches japanisches leer
㊗️	Japanese “congratulations” button	schriftzeichen für gratulation ideograph chinesisches japanisches
㊙️	Japanese “secret” button	schriftzeichen für geheimnis ideograph chinesisches japanisches
🈺	Japanese “open for business” button	schriftzeichen für geöffnet ideograph betrieb chinesisches japanisches
🈵	Japanese “no vacancy” button	schriftzeichen für kein zimmer frei ideograph belegt besetzt chinesisches fülle japanisches kanji
🔴	red circle	roter punkt geometric ball rot
🟠	orange circle	oranger punkt form kreis scheibe
🟡	yellow circle	gelber punkt form gelb gelbe scheibe kreis
🟢	green circle	grüner punkt form grün grüne scheibe kreis
🔵	blue circle	blauer punkt geometric ball blau großer kreis
🟣	purple circle	lila punkt form kreis scheibe violett
🟤	brown circle	brauner punkt braun braune scheibe kreis form
⚫	black circle	schwarzer punkt geometric ball großer kreis rund schwarz
⚪	white circle	weißer punkt geometric ball großer kreis weiß
🟥	red square	rotes quadrat card penalty form rot viereck
🟧	orange square	oranges quadrat form viereck
🟨	yellow square	gelbes quadrat card penalty form gelb viereck
🟩	green square	grünes quadrat form grün viereck
🟦	blue square	blaues quadrat blau viereck form
🟪	purple square	lila quadrat form viereck violett
🟫	brown square	braunes quadrat braun viereck form
⬛	black large square	großes schwarzes quadrat geometric schwarz
⬜	white large square	großes weißes quadrat geometric weiß
◼️	black medium square	mittelgroßes schwarzes quadrat geometric schwarz
◻️	white medium square	mittelgroßes weißes quadrat geometric weiß
◾	black medium-small square	mittelkleines schwarzes quadrat geometric schwarz
◽	white medium-small square	mittelkleines weißes quadrat geometric geometrisch weiß
▪️	black small square	kleines schwarzes quadrat geometric punkt schwarz
▫️	white small square	kleines weißes quadrat geometric weiß
🔶	large orange diamond	große orangefarbene raute geometric orangefarben
🔷	large blue diamond	große blaue raute geometric blau
🔸	small orange diamond	kleine orangefarbene raute geometric orangefarben
🔹	small blue diamond	kleine blaue raute geometric blau
🔺	red triangle pointed up	rotes dreieck mit der spitze nach oben geometric aufwärts rot
🔻	red triangle pointed down	rotes dreieck mit der spitze nach unten geometric abwärts rot
💠	diamond with a dot	rautenform mit punkt comic geometric diamant
🔘	radio button	optionsfeld geometric schaltfläche
🔳	white square button	weiße quadratische schaltfläche geometric outlined quadrat quadratisch weiß
🔲	black square button	schwarze quadratische schaltfläche geometric quadratisch schwarz`],
  ['Flags', `
🏁	chequered flag	zielflagge checkered finish flags game race racing sport win flagge formel 1 karierte nascar rennen
🚩	triangular flag	wimpel construction golf post dreiecksflagge flagge rot standortflagge
🎌	crossed flags	überkreuzte flaggen celebration cross japanese japan japanische
🏴	black flag	schwarze flagge waving fahne wehen wehende
🏳️	white flag	weiße flagge waving fahne wehen wehende
🏳️‍🌈	rainbow flag	regenbogenflagge bisexual gay genderqueer glbt glbtq lesbian lgbt lgbtq lgbtqia pride queer trans transgender bisexuell bunt fahne flagge lesbisch regenbogen schwul
🏳️‍⚧️	transgender flag	flagge blue light pink white
🏴‍☠️	pirate flag	piratenflagge jolly plunder roger treasure pirat piratenfahne schatz
🇦🇨	flag: Ascension Island	flagge
🇦🇩	flag: Andorra	flagge
🇦🇪	flag: United Arab Emirates	flagge vereinigte arabische emirate
🇦🇫	flag: Afghanistan	flagge
🇦🇬	flag: Antigua & Barbuda	flagge und
🇦🇮	flag: Anguilla	flagge
🇦🇱	flag: Albania	flagge albanien
🇦🇲	flag: Armenia	flagge armenien
🇦🇴	flag: Angola	flagge
🇦🇶	flag: Antarctica	flagge antarktis
🇦🇷	flag: Argentina	flagge argentinien
🇦🇸	flag: American Samoa	flagge amerikanisch
🇦🇹	flag: Austria	flagge österreich
🇦🇺	flag: Australia	flagge australien
🇦🇼	flag: Aruba	flagge
🇦🇽	flag: Åland Islands	flagge ålandinseln
🇦🇿	flag: Azerbaijan	flagge aserbaidschan
🇧🇦	flag: Bosnia & Herzegovina	flagge bosnien und herzegowina
🇧🇧	flag: Barbados	flagge
🇧🇩	flag: Bangladesh	flagge bangladesch
🇧🇪	flag: Belgium	flagge belgien
🇧🇫	flag: Burkina Faso	flagge
🇧🇬	flag: Bulgaria	flagge bulgarien
🇧🇭	flag: Bahrain	flagge
🇧🇮	flag: Burundi	flagge
🇧🇯	flag: Benin	flagge
🇧🇱	flag: St. Barthélemy	flagge
🇧🇲	flag: Bermuda	flagge
🇧🇳	flag: Brunei	flagge darussalam
🇧🇴	flag: Bolivia	flagge bolivien
🇧🇶	flag: Caribbean Netherlands	flagge karibische niederlande
🇧🇷	flag: Brazil	flagge brasilien
🇧🇸	flag: Bahamas	flagge
🇧🇹	flag: Bhutan	flagge
🇧🇻	flag: Bouvet Island	flagge bouvetinsel
🇧🇼	flag: Botswana	flagge botsuana
🇧🇾	flag: Belarus	flagge
🇧🇿	flag: Belize	flagge
🇨🇦	flag: Canada	flagge kanada
🇨🇨	flag: Cocos (Keeling) Islands	flagge kokosinseln
🇨🇩	flag: Congo - Kinshasa	flagge kongo
🇨🇫	flag: Central African Republic	flagge zentralafrikanische republik
🇨🇬	flag: Congo - Brazzaville	flagge kongo
🇨🇭	flag: Switzerland	flagge schweiz
🇨🇮	flag: Côte d’Ivoire	flagge
🇨🇰	flag: Cook Islands	flagge cookinseln
🇨🇱	flag: Chile	flagge
🇨🇲	flag: Cameroon	flagge kamerun
🇨🇳	flag: China	flagge
🇨🇴	flag: Colombia	flagge kolumbien
🇨🇵	flag: Clipperton Island	flagge insel
🇨🇶	flag: Sark	flagge
🇨🇷	flag: Costa Rica	flagge
🇨🇺	flag: Cuba	flagge kuba
🇨🇻	flag: Cape Verde	flagge cabo
🇨🇼	flag: Curaçao	flagge
🇨🇽	flag: Christmas Island	flagge weihnachtsinsel
🇨🇾	flag: Cyprus	flagge zypern
🇨🇿	flag: Czechia	flagge tschechien
🇩🇪	flag: Germany	flagge deutschland
🇩🇬	flag: Diego Garcia	flagge
🇩🇯	flag: Djibouti	flagge dschibuti
🇩🇰	flag: Denmark	flagge dänemark
🇩🇲	flag: Dominica	flagge
🇩🇴	flag: Dominican Republic	flagge dominikanische republik
🇩🇿	flag: Algeria	flagge algerien
🇪🇦	flag: Ceuta & Melilla	flagge und
🇪🇨	flag: Ecuador	flagge
🇪🇪	flag: Estonia	flagge estland
🇪🇬	flag: Egypt	flagge ägypten
🇪🇭	flag: Western Sahara	flagge westsahara
🇪🇷	flag: Eritrea	flagge
🇪🇸	flag: Spain	flagge spanien
🇪🇹	flag: Ethiopia	flagge äthiopien
🇪🇺	flag: European Union	flagge europäische
🇫🇮	flag: Finland	flagge finnland
🇫🇯	flag: Fiji	flagge fidschi
🇫🇰	flag: Falkland Islands	flagge falklandinseln
🇫🇲	flag: Micronesia	flagge mikronesien
🇫🇴	flag: Faroe Islands	flagge färöer
🇫🇷	flag: France	flagge frankreich
🇬🇦	flag: Gabon	flagge gabun
🇬🇧	flag: United Kingdom	flagge vereinigtes königreich
🇬🇩	flag: Grenada	flagge
🇬🇪	flag: Georgia	flagge georgien
🇬🇫	flag: French Guiana	flagge französisch guayana
🇬🇬	flag: Guernsey	flagge
🇬🇭	flag: Ghana	flagge
🇬🇮	flag: Gibraltar	flagge
🇬🇱	flag: Greenland	flagge grönland
🇬🇲	flag: Gambia	flagge
🇬🇳	flag: Guinea	flagge
🇬🇵	flag: Guadeloupe	flagge
🇬🇶	flag: Equatorial Guinea	flagge äquatorialguinea
🇬🇷	flag: Greece	flagge griechenland
🇬🇸	flag: South Georgia & South Sandwich Islands	flagge südgeorgien und die südlichen sandwichinseln
🇬🇹	flag: Guatemala	flagge
🇬🇺	flag: Guam	flagge
🇬🇼	flag: Guinea-Bissau	flagge
🇬🇾	flag: Guyana	flagge
🇭🇰	flag: Hong Kong SAR China	flagge sonderverwaltungsregion hongkong
🇭🇲	flag: Heard & McDonald Islands	flagge und mcdonaldinseln
🇭🇳	flag: Honduras	flagge
🇭🇷	flag: Croatia	flagge kroatien
🇭🇹	flag: Haiti	flagge
🇭🇺	flag: Hungary	flagge ungarn
🇮🇨	flag: Canary Islands	flagge kanarische inseln
🇮🇩	flag: Indonesia	flagge indonesien
🇮🇪	flag: Ireland	flagge irland
🇮🇱	flag: Israel	flagge
🇮🇲	flag: Isle of Man	flagge
🇮🇳	flag: India	flagge indien
🇮🇴	flag: British Indian Ocean Territory	flagge britisches territorium im indischen ozean
🇮🇶	flag: Iraq	flagge irak
🇮🇷	flag: Iran	flagge
🇮🇸	flag: Iceland	flagge island
🇮🇹	flag: Italy	flagge italien
🇯🇪	flag: Jersey	flagge
🇯🇲	flag: Jamaica	flagge jamaika
🇯🇴	flag: Jordan	flagge jordanien
🇯🇵	flag: Japan	flagge
🇰🇪	flag: Kenya	flagge kenia
🇰🇬	flag: Kyrgyzstan	flagge kirgisistan
🇰🇭	flag: Cambodia	flagge kambodscha
🇰🇮	flag: Kiribati	flagge
🇰🇲	flag: Comoros	flagge komoren
🇰🇳	flag: St. Kitts & Nevis	flagge und
🇰🇵	flag: North Korea	flagge nordkorea
🇰🇷	flag: South Korea	flagge südkorea
🇰🇼	flag: Kuwait	flagge
🇰🇾	flag: Cayman Islands	flagge kaimaninseln
🇰🇿	flag: Kazakhstan	flagge kasachstan
🇱🇦	flag: Laos	flagge
🇱🇧	flag: Lebanon	flagge libanon
🇱🇨	flag: St. Lucia	flagge
🇱🇮	flag: Liechtenstein	flagge
🇱🇰	flag: Sri Lanka	flagge
🇱🇷	flag: Liberia	flagge
🇱🇸	flag: Lesotho	flagge
🇱🇹	flag: Lithuania	flagge litauen
🇱🇺	flag: Luxembourg	flagge luxemburg
🇱🇻	flag: Latvia	flagge lettland
🇱🇾	flag: Libya	flagge libyen
🇲🇦	flag: Morocco	flagge marokko
🇲🇨	flag: Monaco	flagge
🇲🇩	flag: Moldova	flagge republik moldau
🇲🇪	flag: Montenegro	flagge
🇲🇫	flag: St. Martin	flagge
🇲🇬	flag: Madagascar	flagge madagaskar
🇲🇭	flag: Marshall Islands	flagge marshallinseln
🇲🇰	flag: North Macedonia	flagge nordmazedonien
🇲🇱	flag: Mali	flagge
🇲🇲	flag: Myanmar (Burma)	flagge
🇲🇳	flag: Mongolia	flagge mongolei
🇲🇴	flag: Macao SAR China	flagge sonderverwaltungsregion macau
🇲🇵	flag: Northern Mariana Islands	flagge nördliche marianen
🇲🇶	flag: Martinique	flagge
🇲🇷	flag: Mauritania	flagge mauretanien
🇲🇸	flag: Montserrat	flagge
🇲🇹	flag: Malta	flagge
🇲🇺	flag: Mauritius	flagge
🇲🇻	flag: Maldives	flagge malediven
🇲🇼	flag: Malawi	flagge
🇲🇽	flag: Mexico	flagge mexiko
🇲🇾	flag: Malaysia	flagge
🇲🇿	flag: Mozambique	flagge mosambik
🇳🇦	flag: Namibia	flagge
🇳🇨	flag: New Caledonia	flagge neukaledonien
🇳🇪	flag: Niger	flagge
🇳🇫	flag: Norfolk Island	flagge norfolkinsel
🇳🇬	flag: Nigeria	flagge
🇳🇮	flag: Nicaragua	flagge
🇳🇱	flag: Netherlands	flagge niederlande
🇳🇴	flag: Norway	flagge norwegen
🇳🇵	flag: Nepal	flagge
🇳🇷	flag: Nauru	flagge
🇳🇺	flag: Niue	flagge
🇳🇿	flag: New Zealand	flagge neuseeland
🇴🇲	flag: Oman	flagge
🇵🇦	flag: Panama	flagge
🇵🇪	flag: Peru	flagge
🇵🇫	flag: French Polynesia	flagge französisch polynesien
🇵🇬	flag: Papua New Guinea	flagge neuguinea
🇵🇭	flag: Philippines	flagge philippinen
🇵🇰	flag: Pakistan	flagge
🇵🇱	flag: Poland	flagge polen
🇵🇲	flag: St. Pierre & Miquelon	flagge und
🇵🇳	flag: Pitcairn Islands	flagge pitcairninseln
🇵🇷	flag: Puerto Rico	flagge
🇵🇸	flag: Palestinian Territories	flagge palästinensische autonomiegebiete
🇵🇹	flag: Portugal	flagge
🇵🇼	flag: Palau	flagge
🇵🇾	flag: Paraguay	flagge
🇶🇦	flag: Qatar	flagge katar
🇷🇪	flag: Réunion	flagge
🇷🇴	flag: Romania	flagge rumänien
🇷🇸	flag: Serbia	flagge serbien
🇷🇺	flag: Russia	flagge russland
🇷🇼	flag: Rwanda	flagge ruanda
🇸🇦	flag: Saudi Arabia	flagge arabien
🇸🇧	flag: Solomon Islands	flagge salomonen
🇸🇨	flag: Seychelles	flagge seychellen
🇸🇩	flag: Sudan	flagge
🇸🇪	flag: Sweden	flagge schweden
🇸🇬	flag: Singapore	flagge singapur
🇸🇭	flag: St. Helena	flagge
🇸🇮	flag: Slovenia	flagge slowenien
🇸🇯	flag: Svalbard & Jan Mayen	flagge spitzbergen und
🇸🇰	flag: Slovakia	flagge slowakei
🇸🇱	flag: Sierra Leone	flagge
🇸🇲	flag: San Marino	flagge
🇸🇳	flag: Senegal	flagge
🇸🇴	flag: Somalia	flagge
🇸🇷	flag: Suriname	flagge
🇸🇸	flag: South Sudan	flagge südsudan
🇸🇹	flag: São Tomé & Príncipe	flagge und
🇸🇻	flag: El Salvador	flagge
🇸🇽	flag: Sint Maarten	flagge
🇸🇾	flag: Syria	flagge syrien
🇸🇿	flag: Eswatini	flagge
🇹🇦	flag: Tristan da Cunha	flagge
🇹🇨	flag: Turks & Caicos Islands	flagge und caicosinseln
🇹🇩	flag: Chad	flagge tschad
🇹🇫	flag: French Southern Territories	flagge französische süd und antarktisgebiete
🇹🇬	flag: Togo	flagge
🇹🇭	flag: Thailand	flagge
🇹🇯	flag: Tajikistan	flagge tadschikistan
🇹🇰	flag: Tokelau	flagge
🇹🇱	flag: Timor-Leste	flagge
🇹🇲	flag: Turkmenistan	flagge
🇹🇳	flag: Tunisia	flagge tunesien
🇹🇴	flag: Tonga	flagge
🇹🇷	flag: Türkiye	flagge türkei
🇹🇹	flag: Trinidad & Tobago	flagge und
🇹🇻	flag: Tuvalu	flagge
🇹🇼	flag: Taiwan	flagge
🇹🇿	flag: Tanzania	flagge tansania
🇺🇦	flag: Ukraine	flagge
🇺🇬	flag: Uganda	flagge
🇺🇲	flag: U.S. Outlying Islands	flagge amerikanische überseeinseln
🇺🇳	flag: United Nations	flagge vereinte nationen
🇺🇸	flag: United States	flagge vereinigte staaten
🇺🇾	flag: Uruguay	flagge
🇺🇿	flag: Uzbekistan	flagge usbekistan
🇻🇦	flag: Vatican City	flagge vatikanstadt
🇻🇨	flag: St. Vincent & Grenadines	flagge und die grenadinen
🇻🇪	flag: Venezuela	flagge
🇻🇬	flag: British Virgin Islands	flagge britische jungferninseln
🇻🇮	flag: U.S. Virgin Islands	flagge amerikanische jungferninseln
🇻🇳	flag: Vietnam	flagge
🇻🇺	flag: Vanuatu	flagge
🇼🇫	flag: Wallis & Futuna	flagge und
🇼🇸	flag: Samoa	flagge
🇽🇰	flag: Kosovo	flagge
🇾🇪	flag: Yemen	flagge jemen
🇾🇹	flag: Mayotte	flagge
🇿🇦	flag: South Africa	flagge südafrika
🇿🇲	flag: Zambia	flagge sambia
🇿🇼	flag: Zimbabwe	flagge simbabwe
🏴󠁧󠁢󠁥󠁮󠁧󠁿	flag: England	flagge
🏴󠁧󠁢󠁳󠁣󠁴󠁿	flag: Scotland	flagge schottland
🏴󠁧󠁢󠁷󠁬󠁳󠁿	flag: Wales	flagge`],
];
