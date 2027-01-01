#!/usr/bin/env python3
"""The short front page in nine languages, with its language buttons.
Writes README.md (English), docs/README.<xx>.md and docs/buttons/*.svg (the other pictures: front_art.py). Change the words here, then run it."""
import os
ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')
D = 'https://github.com/pfkellogg/fm1-big-screen/releases/latest/download/'
AND = 'https://github.com/pfkellogg/fm1-big-screen-android'
A = AND + '/releases/latest/download/'
WIFI = 'https://aikellogg.com/#/wifi'
NAMES = [('en', 'English'), ('es', 'Español'), ('pt', 'Português'), ('fr', 'Français'), ('de', 'Deutsch'),
         ('it', 'Italiano'), ('ja', '日本語'), ('zh', '中文'), ('ru', 'Русский')]
T = {}
T['en'] = dict(
    lead="**See your M-VAVE FM-1's tiny screen as big as you like**, on your computer, tablet, phone or TV. Turn a knob, and the big screen changes with the little one. Free.",
    alt="The FM-1's screen in FM-1 Big Screen", dl='Download (free, for every device)',
    th=('Your device', 'Click to download', 'The first time you open it'), win='10 and 11',
    mac='Unzip it and open the app. If the Mac says no: **System Settings → Privacy & Security → Open Anyway**',
    wino='If Windows stops it: **More info → Run anyway**', andr='Steps for Android', lin='`chmod +x` the file and run it',
    code="Don't use GitHub's green **Code** button: that is not the app. Smaller downloads are [in the guide]({G}#download-1).",
    steps='Four steps', s1='**Download** the app for your device, above.',
    s2='**Plug in** the FM-1 with a USB data cable (some cables only charge), and turn it on.',
    s3='**Open** FM-1 Big Screen. It tells you which firmware your FM-1 has, and what to do next.',
    s4="**Put a Big Screen firmware on the FM-1**, if it doesn't have one yet. [Pick one here]({F}).",
    save="**Save your own sounds first:** a new firmware can replace them. You can [go back]({G}#going-back-is-easy) to M-VAVE's firmware whenever you like.",
    watch='**Rather watch?** [FM-1 Big Screen Made Easy, in 4 steps]({V}) (5 minutes).', know='Good to know',
    new='**New: Bandleader.** A band beside your FM-1: drums, bass, chords and melody. Press **H**, then the yellow **Bandleader** button. [Watch and listen]({C}) (5 minutes), or [read how]({G}#new-in-1433-bandleader-sounds-into-fm-1-slots-and-master-sync).',
    k1='**No cable?** It also works [over Wi-Fi]({W}), with a firmware that has Wi-Fi.',
    k2="**M-VAVE's own V16 firmware** can't show on the big screen: only M-VAVE can add that.",
    k3="**SHRUB** is no longer supported here. Please use Steve Duda's [online editor]({E}) or [plug-in]({P}).",
    more='More', m1="[The full guide]({G}): every feature, every version's news, and help when something goes wrong",
    m2='[For firmware authors]({G}#for-firmware-authors-the-best-practice-guide) and [for the curious]({G}#for-the-curious): how it works, and how to build it',
    q='Questions?', sup='Support the Patrick Kellogg Foundation for the Performing Arts in Colombia:',
    thx="Thanks to M-VAVE for opening the FM-1's firmware. This is not an official M-VAVE product. License:")
T['es'] = dict(
    lead='**Mira la pequeña pantalla de tu M-VAVE FM-1 tan grande como quieras**, en tu computadora, tableta, teléfono o televisor. Gira una perilla y la pantalla grande cambia con la pequeña. Gratis.',
    alt='La pantalla del FM-1 en FM-1 Big Screen', dl='Descarga (gratis, para todos tus aparatos)',
    th=('Tu aparato', 'Haz clic para descargar', 'La primera vez que la abras'), win='10 y 11',
    mac='Descomprime el archivo y abre la app. Si la Mac no la deja abrir: **Ajustes del Sistema → Privacidad y seguridad → Abrir igualmente**',
    wino='Si Windows la detiene: **Más información → Ejecutar de todas formas**', andr='Pasos para Android', lin='Haz `chmod +x` al archivo y ejecútalo',
    code='No uses el botón verde **Code** de GitHub: esa no es la app. Hay descargas más pequeñas [en la guía]({G}#download-1) (en inglés).',
    steps='Cuatro pasos', s1='**Descarga** la app para tu aparato, arriba.',
    s2='**Conecta** el FM-1 con un cable USB de datos (algunos cables solo cargan) y enciéndelo.',
    s3='**Abre** FM-1 Big Screen. Te dice qué firmware tiene tu FM-1 y qué hacer después.',
    s4='**Pon un firmware Big Screen en el FM-1**, si todavía no tiene uno. [Elige uno aquí]({F}).',
    save='**Guarda antes tus propios sonidos:** un firmware nuevo puede reemplazarlos. Puedes [volver]({G}#going-back-is-easy) al firmware de M-VAVE cuando quieras.',
    watch='**¿Prefieres un video?** [FM-1 Big Screen en 4 pasos]({V}) (5 minutos, en inglés).', know='Bueno saberlo',
    new='**Nuevo: Bandleader.** Una banda junto a tu FM-1: batería, bajo, acordes y melodía. Pulsa **H** y luego el botón amarillo **Bandleader**. [Mira y escucha]({C}) (5 minutos).',
    k1='**¿Sin cable?** También funciona [por Wi-Fi]({W}), con un firmware que tenga Wi-Fi.',
    k2='**El firmware V16 de M-VAVE** no se puede ver en la pantalla grande: solo M-VAVE puede añadir eso.',
    k3='**SHRUB** ya no tiene soporte aquí. Usa el [editor en línea]({E}) o el [plug-in]({P}) de Steve Duda.',
    more='Más', m1='[La guía completa]({G}) (en inglés): todas las funciones, las novedades de cada versión y ayuda si algo sale mal',
    m2='[Para autores de firmware]({G}#for-firmware-authors-the-best-practice-guide) y [para curiosos]({G}#for-the-curious) (en inglés): cómo funciona y cómo compilarla',
    q='¿Preguntas?', sup='Apoya a la Patrick Kellogg Foundation for the Performing Arts en Colombia:',
    thx='Gracias a M-VAVE por abrir el firmware del FM-1. Este no es un producto oficial de M-VAVE. Licencia:')
T['pt'] = dict(
    lead='**Veja a telinha do seu M-VAVE FM-1 do tamanho que quiser**, no computador, tablet, celular ou TV. Gire um botão e a tela grande muda junto com a pequena. Grátis.',
    alt='A tela do FM-1 no FM-1 Big Screen', dl='Baixe (grátis, para todos os aparelhos)',
    th=('Seu aparelho', 'Clique para baixar', 'Na primeira vez que abrir'), win='10 e 11',
    mac='Descompacte o arquivo e abra o app. Se o Mac não deixar: **Ajustes do Sistema → Privacidade e Segurança → Abrir Mesmo Assim**',
    wino='Se o Windows bloquear: **Mais informações → Executar assim mesmo**', andr='Passos para Android', lin='Use `chmod +x` no arquivo e execute',
    code='Não use o botão verde **Code** do GitHub: aquilo não é o app. Há downloads menores [no guia]({G}#download-1) (em inglês).',
    steps='Quatro passos', s1='**Baixe** o app para o seu aparelho, acima.',
    s2='**Conecte** o FM-1 com um cabo USB de dados (alguns cabos só carregam) e ligue-o.',
    s3='**Abra** o FM-1 Big Screen. Ele diz qual firmware o seu FM-1 tem e o que fazer depois.',
    s4='**Coloque um firmware Big Screen no FM-1**, se ele ainda não tiver um. [Escolha um aqui]({F}).',
    save='**Salve antes os seus próprios sons:** um firmware novo pode substituí-los. Você pode [voltar]({G}#going-back-is-easy) ao firmware da M-VAVE quando quiser.',
    watch='**Prefere um vídeo?** [FM-1 Big Screen em 4 passos]({V}) (5 minutos, em inglês).', know='Bom saber',
    new='**Novo: Bandleader.** Uma banda ao lado da sua FM-1: bateria, baixo, acordes e melodia. Aperte **H** e depois o botão amarelo **Bandleader**. [Veja e ouça]({C}) (5 minutos, em inglês).',
    k1='**Sem cabo?** Também funciona [por Wi-Fi]({W}), com um firmware que tenha Wi-Fi.',
    k2='**O firmware V16 da própria M-VAVE** não aparece na tela grande: só a M-VAVE pode adicionar isso.',
    k3='**SHRUB** não tem mais suporte aqui. Use o [editor online]({E}) ou o [plug-in]({P}) do Steve Duda.',
    more='Mais', m1='[O guia completo]({G}) (em inglês): todos os recursos, as novidades de cada versão e ajuda quando algo dá errado',
    m2='[Para autores de firmware]({G}#for-firmware-authors-the-best-practice-guide) e [para curiosos]({G}#for-the-curious) (em inglês): como funciona e como compilar',
    q='Perguntas?', sup='Apoie a Patrick Kellogg Foundation for the Performing Arts na Colômbia:',
    thx='Obrigado à M-VAVE por abrir o firmware do FM-1. Este não é um produto oficial da M-VAVE. Licença:')
T['fr'] = dict(
    lead="**Voyez le petit écran de votre M-VAVE FM-1 aussi grand que vous voulez**, sur votre ordinateur, tablette, téléphone ou télé. Tournez un bouton, et le grand écran change avec le petit. Gratuit.",
    alt="L'écran du FM-1 dans FM-1 Big Screen", dl='Télécharger (gratuit, pour tous vos appareils)',
    th=('Votre appareil', 'Cliquez pour télécharger', 'La première fois que vous ouvrez'), win='10 et 11',
    mac="Décompressez le fichier et ouvrez l'app. Si le Mac refuse : **Réglages Système → Confidentialité et sécurité → Ouvrir quand même**",
    wino='Si Windows la bloque : **Informations complémentaires → Exécuter quand même**', andr='Étapes pour Android', lin='Faites `chmod +x` sur le fichier, puis lancez-le',
    code="N'utilisez pas le bouton vert **Code** de GitHub : ce n'est pas l'app. Des fichiers plus petits sont [dans le guide]({G}#download-1) (en anglais).",
    steps='Quatre étapes', s1="**Téléchargez** l'app pour votre appareil, ci-dessus.",
    s2='**Branchez** le FM-1 avec un câble USB de données (certains câbles ne font que charger), et allumez-le.',
    s3='**Ouvrez** FM-1 Big Screen. Il vous dit quel firmware a votre FM-1, et quoi faire ensuite.',
    s4="**Mettez un firmware Big Screen sur le FM-1**, s'il n'en a pas encore. [Choisissez-en un ici]({F}).",
    save="**Sauvegardez d'abord vos propres sons :** un nouveau firmware peut les remplacer. Vous pouvez [revenir]({G}#going-back-is-easy) au firmware de M-VAVE quand vous voulez.",
    watch='**Vous préférez une vidéo ?** [FM-1 Big Screen en 4 étapes]({V}) (5 minutes, en anglais).', know='Bon à savoir',
    new='**Nouveau : Bandleader.** Un groupe à côté de votre FM-1 : batterie, basse, accords et mélodie. Appuyez sur **H**, puis sur le bouton jaune **Bandleader**. [Regardez et écoutez]({C}) (5 minutes).',
    k1='**Pas de câble ?** Ça marche aussi [en Wi-Fi]({W}), avec un firmware qui a le Wi-Fi.',
    k2="**Le firmware V16 de M-VAVE** ne peut pas s'afficher sur le grand écran : seul M-VAVE peut l'ajouter.",
    k3="**SHRUB** n'est plus pris en charge ici. Utilisez [l'éditeur en ligne]({E}) ou le [plug-in]({P}) de Steve Duda.",
    more='Plus', m1='[Le guide complet]({G}) (en anglais) : toutes les fonctions, les nouveautés de chaque version, et de l\'aide en cas de problème',
    m2='[Pour les auteurs de firmwares]({G}#for-firmware-authors-the-best-practice-guide) et [pour les curieux]({G}#for-the-curious) (en anglais) : comment ça marche, et comment le compiler',
    q='Des questions ?', sup='Soutenez la Patrick Kellogg Foundation for the Performing Arts en Colombie :',
    thx="Merci à M-VAVE d'avoir ouvert le firmware du FM-1. Ce n'est pas un produit officiel de M-VAVE. Licence :")
T['de'] = dict(
    lead='**Sieh den kleinen Bildschirm deines M-VAVE FM-1 so groß, wie du willst**, auf Computer, Tablet, Handy oder Fernseher. Dreh an einem Regler, und der große Bildschirm ändert sich mit dem kleinen. Kostenlos.',
    alt='Der Bildschirm des FM-1 in FM-1 Big Screen', dl='Herunterladen (kostenlos, für jedes Gerät)',
    th=('Dein Gerät', 'Zum Herunterladen klicken', 'Beim ersten Öffnen'), win='10 und 11',
    mac='Entpacke die Datei und öffne die App. Wenn der Mac sie nicht öffnet: **Systemeinstellungen → Datenschutz & Sicherheit → Dennoch öffnen**',
    wino='Wenn Windows sie stoppt: **Weitere Informationen → Trotzdem ausführen**', andr='Schritte für Android', lin='`chmod +x` auf die Datei anwenden und starten',
    code='Nimm nicht den grünen **Code**-Knopf von GitHub: Das ist nicht die App. Kleinere Downloads stehen [in der Anleitung]({G}#download-1) (auf Englisch).',
    steps='Vier Schritte', s1='**Lade** oben die App für dein Gerät herunter.',
    s2='**Schließ** den FM-1 mit einem USB-Datenkabel an (manche Kabel laden nur) und schalte ihn ein.',
    s3='**Öffne** FM-1 Big Screen. Es sagt dir, welche Firmware dein FM-1 hat und was als Nächstes zu tun ist.',
    s4='**Spiel eine Big-Screen-Firmware auf den FM-1**, falls er noch keine hat. [Hier eine aussuchen]({F}).',
    save='**Sichere zuerst deine eigenen Sounds:** Eine neue Firmware kann sie ersetzen. Du kannst jederzeit zur Firmware von M-VAVE [zurückkehren]({G}#going-back-is-easy).',
    watch='**Lieber ein Video?** [FM-1 Big Screen in 4 Schritten]({V}) (5 Minuten, auf Englisch).', know='Gut zu wissen',
    new='**Neu: Bandleader.** Eine Band neben deinem FM-1: Drums, Bass, Akkorde und Melodie. Drück **H**, dann den gelben Knopf **Bandleader**. [Ansehen und anhören]({C}) (5 Minuten).',
    k1='**Kein Kabel?** Es geht auch [über WLAN]({W}), mit einer Firmware, die WLAN hat.',
    k2='**Die V16-Firmware von M-VAVE** kann nicht auf dem großen Bildschirm erscheinen: Das kann nur M-VAVE einbauen.',
    k3='**SHRUB** wird hier nicht mehr unterstützt. Nimm bitte den [Online-Editor]({E}) oder das [Plug-in]({P}) von Steve Duda.',
    more='Mehr', m1='[Die ganze Anleitung]({G}) (auf Englisch): alle Funktionen, die Neuigkeiten jeder Version und Hilfe, wenn etwas nicht klappt',
    m2='[Für Firmware-Autoren]({G}#for-firmware-authors-the-best-practice-guide) und [für Neugierige]({G}#for-the-curious) (auf Englisch): wie es funktioniert und wie man es selbst baut',
    q='Fragen?', sup='Unterstütze die Patrick Kellogg Foundation for the Performing Arts in Kolumbien:',
    thx='Danke an M-VAVE für die offene Firmware des FM-1. Dies ist kein offizielles Produkt von M-VAVE. Lizenz:')
T['it'] = dict(
    lead='**Guarda il piccolo schermo del tuo M-VAVE FM-1 grande quanto vuoi**, su computer, tablet, telefono o TV. Gira una manopola e lo schermo grande cambia insieme a quello piccolo. Gratis.',
    alt='Lo schermo dell\'FM-1 in FM-1 Big Screen', dl='Scarica (gratis, per ogni dispositivo)',
    th=('Il tuo dispositivo', 'Clicca per scaricare', 'La prima volta che la apri'), win='10 e 11',
    mac="Decomprimi il file e apri l'app. Se il Mac non la apre: **Impostazioni di Sistema → Privacy e sicurezza → Apri comunque**",
    wino='Se Windows la blocca: **Ulteriori informazioni → Esegui comunque**', andr='Passi per Android', lin='Dai `chmod +x` al file ed eseguilo',
    code="Non usare il pulsante verde **Code** di GitHub: quella non è l'app. I download più piccoli sono [nella guida]({G}#download-1) (in inglese).",
    steps='Quattro passi', s1="**Scarica** l'app per il tuo dispositivo, qui sopra.",
    s2="**Collega** l'FM-1 con un cavo USB dati (alcuni cavi caricano soltanto) e accendilo.",
    s3='**Apri** FM-1 Big Screen. Ti dice quale firmware ha il tuo FM-1 e cosa fare dopo.',
    s4="**Metti un firmware Big Screen sull'FM-1**, se non ne ha ancora uno. [Scegline uno qui]({F}).",
    save='**Salva prima i tuoi suoni:** un nuovo firmware può sostituirli. Puoi [tornare]({G}#going-back-is-easy) al firmware di M-VAVE quando vuoi.',
    watch='**Preferisci un video?** [FM-1 Big Screen in 4 passi]({V}) (5 minuti, in inglese).', know='Buono a sapersi',
    new='**Novità: Bandleader.** Una band accanto alla tua FM-1: batteria, basso, accordi e melodia. Premi **H**, poi il pulsante giallo **Bandleader**. [Guarda e ascolta]({C}) (5 minuti, in inglese).',
    k1='**Niente cavo?** Funziona anche [via Wi-Fi]({W}), con un firmware che ha il Wi-Fi.',
    k2='**Il firmware V16 di M-VAVE** non può apparire sul grande schermo: solo M-VAVE può aggiungerlo.',
    k3="**SHRUB** non è più supportato qui. Usa [l'editor online]({E}) o il [plug-in]({P}) di Steve Duda.",
    more='Altro', m1='[La guida completa]({G}) (in inglese): tutte le funzioni, le novità di ogni versione e aiuto quando qualcosa va storto',
    m2='[Per gli autori di firmware]({G}#for-firmware-authors-the-best-practice-guide) e [per i curiosi]({G}#for-the-curious) (in inglese): come funziona e come compilarla',
    q='Domande?', sup='Sostieni la Patrick Kellogg Foundation for the Performing Arts in Colombia:',
    thx="Grazie a M-VAVE per aver aperto il firmware dell'FM-1. Questo non è un prodotto ufficiale M-VAVE. Licenza:")
T['ja'] = dict(
    lead='**M-VAVE FM-1の小さな画面を、好きなだけ大きく。** パソコン、タブレット、スマホ、テレビで見られます。つまみを回すと、大きな画面も小さな画面と一緒に変わります。無料です。',
    alt='FM-1 Big Screenに映したFM-1の画面', dl='ダウンロード（無料、どの機器にも）',
    th=('お使いの機器', 'クリックしてダウンロード', '初めて開くとき'), win='10 / 11',
    mac='zipを展開してアプリを開きます。Macに止められたら：**システム設定 → プライバシーとセキュリティ → このまま開く**',
    wino='Windowsに止められたら：**詳細情報 → 実行**', andr='Androidの手順', lin='ファイルに `chmod +x` をして実行します',
    code='GitHubの緑の **Code** ボタンは使わないでください。アプリではありません。小さいサイズ版は[ガイド]({G}#download-1)（英語）にあります。',
    steps='4つのステップ', s1='上の表から、お使いの機器のアプリを**ダウンロード**します。',
    s2='FM-1をUSBデータケーブルで**つなぎ**、電源を入れます（充電しかできないケーブルもあります）。',
    s3='FM-1 Big Screenを**開きます**。FM-1のファームウェアの種類と、次にすることを教えてくれます。',
    s4='まだ入っていなければ、**FM-1にBig Screen対応ファームウェアを入れます**。[ここで選べます]({F})。',
    save='**先に自分の音色を保存してください。** 新しいファームウェアで上書きされることがあります。M-VAVEのファームウェアには、いつでも[戻せます]({G}#going-back-is-easy)。',
    watch='**動画で見たい方は** [4ステップでわかるFM-1 Big Screen]({V})（5分、英語）をどうぞ。', know='知っておくと便利',
    new='**新機能：Bandleader。** FM-1と一緒に演奏するバンドです。ドラム、ベース、コード、メロディ。**H** を押して、黄色の **Bandleader** ボタンを押します。[動画を見る]({C})（5分、英語）。',
    k1='**ケーブルなしでも：** Wi-Fi対応のファームウェアなら、[Wi-Fi]({W})でも使えます。',
    k2='**M-VAVE純正のV16ファームウェア**は大画面に映せません。対応できるのはM-VAVEだけです。',
    k3='**SHRUB**のサポートは終了しました。Steve Duda氏の[オンラインエディター]({E})か[プラグイン]({P})をお使いください。',
    more='もっと詳しく', m1='[完全ガイド]({G})（英語）：全機能、各バージョンの新機能、困ったときの対処法',
    m2='[ファームウェア作者の方へ]({G}#for-firmware-authors-the-best-practice-guide)、[しくみを知りたい方へ]({G}#for-the-curious)（英語）：しくみとビルド方法',
    q='ご質問はこちら：', sup='コロンビアの舞台芸術を支えるPatrick Kellogg Foundation for the Performing Artsへのご支援：',
    thx='FM-1のファームウェアを公開してくれたM-VAVEに感謝します。これはM-VAVEの公式製品ではありません。ライセンス：')
T['zh'] = dict(
    lead='**把 M-VAVE FM-1 的小屏幕放大，想多大就多大**，电脑、平板、手机、电视都可以。转动旋钮，大屏幕会和小屏幕一起变化。免费。',
    alt='FM-1 Big Screen 中显示的 FM-1 屏幕', dl='下载（免费，支持各种设备）',
    th=('你的设备', '点击下载', '第一次打开时'), win='10 和 11',
    mac='解压后打开应用。如果 Mac 不让打开：**系统设置 → 隐私与安全性 → 仍要打开**',
    wino='如果 Windows 拦截：**更多信息 → 仍要运行**', andr='安卓步骤', lin='对文件执行 `chmod +x`，然后运行',
    code='不要用 GitHub 的绿色 **Code** 按钮，那不是应用。更小的版本在[指南]({G}#download-1)里（英文）。',
    steps='四个步骤', s1='在上面**下载**适合你设备的应用。',
    s2='用 USB 数据线**连接** FM-1（有些线只能充电），然后开机。',
    s3='**打开** FM-1 Big Screen。它会告诉你 FM-1 装的是哪个固件，以及下一步做什么。',
    s4='如果 FM-1 还没有 Big Screen 固件，就**装一个**。[在这里选择]({F})。',
    save='**请先保存你自己的音色：** 新固件可能会覆盖它们。你随时可以[换回]({G}#going-back-is-easy) M-VAVE 的固件。',
    watch='**想看视频？** [四步学会 FM-1 Big Screen]({V})（5 分钟，英文）。', know='小提示',
    new='**新功能：Bandleader。** 陪 FM-1 一起演奏的乐队：鼓、贝斯、和弦和旋律。按 **H**，再点黄色的 **Bandleader** 按钮。[看视频]({C})（5 分钟，英文）。',
    k1='**不想用线？** 装上支持 Wi-Fi 的固件，也可以[通过 Wi-Fi]({W}) 使用。',
    k2='**M-VAVE 官方的 V16 固件**无法显示在大屏幕上：只有 M-VAVE 才能加入这个功能。',
    k3='这里不再支持 **SHRUB**。请使用 Steve Duda 的[在线编辑器]({E})或[插件]({P})。',
    more='更多', m1='[完整指南]({G})（英文）：所有功能、各版本的新内容，以及出问题时的帮助',
    m2='[写给固件作者]({G}#for-firmware-authors-the-best-practice-guide)和[写给好奇的人]({G}#for-the-curious)（英文）：工作原理和编译方法',
    q='有问题？', sup='支持哥伦比亚的 Patrick Kellogg Foundation for the Performing Arts（表演艺术基金会）：',
    thx='感谢 M-VAVE 开放 FM-1 的固件。这不是 M-VAVE 的官方产品。许可证：')
T['ru'] = dict(
    lead='**Маленький экран вашего M-VAVE FM-1 — такой большой, как вам нужно**: на компьютере, планшете, телефоне или телевизоре. Поверните ручку, и большой экран изменится вместе с маленьким. Бесплатно.',
    alt='Экран FM-1 в FM-1 Big Screen', dl='Скачать (бесплатно, для любого устройства)',
    th=('Ваше устройство', 'Нажмите, чтобы скачать', 'При первом запуске'), win='10 и 11',
    mac='Распакуйте файл и откройте приложение. Если Mac не разрешает: **Системные настройки → Конфиденциальность и безопасность → Все равно открыть**',
    wino='Если Windows блокирует: **Подробнее → Выполнить в любом случае**', andr='Шаги для Android', lin='Выполните `chmod +x` для файла и запустите его',
    code='Не нажимайте зелёную кнопку **Code** на GitHub: это не приложение. Файлы поменьше есть [в руководстве]({G}#download-1) (на английском).',
    steps='Четыре шага', s1='**Скачайте** приложение для вашего устройства по ссылке выше.',
    s2='**Подключите** FM-1 кабелем USB для передачи данных (некоторые кабели только заряжают) и включите его.',
    s3='**Откройте** FM-1 Big Screen. Приложение скажет, какая прошивка стоит на FM-1 и что делать дальше.',
    s4='**Установите на FM-1 прошивку с Big Screen**, если её ещё нет. [Выбрать здесь]({F}).',
    save='**Сначала сохраните свои звуки:** новая прошивка может их заменить. [Вернуться]({G}#going-back-is-easy) к прошивке M-VAVE можно в любой момент.',
    watch='**Удобнее видео?** [FM-1 Big Screen за 4 шага]({V}) (5 минут, на английском).', know='Полезно знать',
    new='**Новое: Bandleader.** Группа рядом с вашим FM-1: ударные, бас, аккорды и мелодия. Нажмите **H**, затем жёлтую кнопку **Bandleader**. [Посмотреть и послушать]({C}) (5 минут, на английском).',
    k1='**Без кабеля?** Приложение работает и [по Wi-Fi]({W}), если в прошивке есть Wi-Fi.',
    k2='**Собственная прошивка M-VAVE V16** на большом экране не показывается: добавить это может только M-VAVE.',
    k3='**SHRUB** здесь больше не поддерживается. Используйте [онлайн-редактор]({E}) или [плагин]({P}) Стива Дуды.',
    more='Ещё', m1='[Полное руководство]({G}) (на английском): все функции, новости каждой версии и помощь, если что-то пошло не так',
    m2='[Авторам прошивок]({G}#for-firmware-authors-the-best-practice-guide) и [любопытным]({G}#for-the-curious) (на английском): как всё устроено и как собрать приложение',
    q='Вопросы?', sup='Поддержите Patrick Kellogg Foundation for the Performing Arts в Колумбии:',
    thx='Спасибо M-VAVE за открытую прошивку FM-1. Это не официальный продукт M-VAVE. Лицензия:')
# "Wi-Fi Is Here" in the page's own language, where there is one
WIFI_VIDEO = dict(es='-spZoeS6-A0', de='pzK_bGgR6U8', fr='_RcAdTXPgRg', ja='I3Bp3V2x8xg', zh='73ixiLs7-6Q', ru='t-1a_Nq7ph4')

# the Bandleader film, in the page's own language, where there is one
BAND_VIDEO = dict(en='ccCb-p3IYkI', es='WSZjbCKFC6w', de='V8w0VJbA5W0', fr='1lWJNWuJVgY')


def button(name, on):
    # the chosen one lit blue, as the FM-1 shows its chosen track
    bg, fg, edge = ('#5596ff', '#000', '#5596ff') if on else ('#000', '#fff', '#4b5563')
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="150" height="44" viewBox="0 0 150 44" role="img" aria-label="{name}">'
            f'<rect x="1" y="1" width="148" height="42" rx="6" fill="{bg}" stroke="{edge}" stroke-width="2"/>'
            f'<text x="75" y="29" text-anchor="middle" font-family="-apple-system,Segoe UI,Roboto,Noto Sans,Noto Sans CJK SC,Arial,sans-serif" '
            f'font-size="19" font-weight="700" fill="{fg}">{name}</text></svg>\n')


def page(l):
    t, top = T[l], l == 'en'
    up, here = ('', 'docs/') if top else ('../', '')
    links = dict(G=here + 'GUIDE.md', F='https://aikellogg.com/#/bigscreen-fws', V='https://youtu.be/K2SAVUCW7FE',
                 W='https://youtu.be/' + WIFI_VIDEO[l] if l in WIFI_VIDEO else WIFI,
                 C='https://youtu.be/' + BAND_VIDEO.get(l, BAND_VIDEO['en']),
                 E='https://shrub.audio/editor/', P='https://shrub.audio/plugin/')
    t = {k: v if isinstance(v, tuple) else v.format(**links) for k, v in t.items()}
    def target(k):
        return (up + 'README.md') if k == 'en' else f'{here}README.{k}.md'
    bar = '\n'.join(f'<a href="{target(k)}"><img src="{here}buttons/{k}{"-on" if k == l else ""}.svg" alt="{n}" height="44"></a>' for k, n in NAMES)
    files = (('mac', 'Mac', D + 'FM-1-Mirror-mac.zip'), ('windows', 'Windows', D + 'FM-1-Mirror-windows.exe'),
             ('android', 'Android', A + 'FM-1-Mirror-Spyglass-android.apk'), ('linux', 'Linux', D + 'FM-1-Mirror-linux'))
    get = t['th'][1] + ':\n\n' + '\n'.join(f'<a href="{u}"><img src="{here}front/{k}.svg" alt="{t["th"][1]}: {n}" height="72"></a>' for k, n, u in files)
    return f'''<img src="{here}front/hero.png" alt="FM-1 Big Screen. {t['alt']}" width="100%">

{bar}

{t['lead']}

## {t['dl']}

{get}

| {t['th'][0]} | {t['th'][2]} |
|---|---|
| **Mac** | {t['mac']} |
| **Windows** {t['win']} | {t['wino']} |
| **Android**, Fire Stick, onn TV | [{t['andr']}]({AND if top else f'{AND}/blob/main/docs/README.{l}.md'}) |
| **Linux** | {t['lin']} |

{t['code']}

## {t['steps']}

1. {t['s1']}
2. {t['s2']}
3. {t['s3']}
4. {t['s4']}

{t['save']}

{t['watch']}

## {t['know']}

- {t['new']}
- {t['k1']}
- {t['k2']}
- {t['k3']}

## {t['more']}

- {t['m1']}
- {t['m2']}
- {t['q']} **pfkellogg@gmail.com**

{t['sup']} https://ko-fi.com/aikellogg

{t['thx']} [GPL-3.0]({up}LICENSE).

3D FM-1: [Joakim Eriksson](https://github.com/joakimeriksson/fm1-emu).
'''


os.makedirs(os.path.join(ROOT, 'docs/buttons'), exist_ok=True)
for l, name in NAMES:
    assert T[l].keys() == T['en'].keys(), l
    for on in (False, True):
        open(os.path.join(ROOT, f'docs/buttons/{l}{"-on" if on else ""}.svg'), 'w').write(button(name, on))
    open(os.path.join(ROOT, 'README.md' if l == 'en' else f'docs/README.{l}.md'), 'w').write(page(l))
