# dubPlanetar — Mini simulateurs Système Solaire

**Version 3.0.27**

Manuel illustré : [https://creations-daniel-dube.github.io/dubplanetar/documentation/](https://creations-daniel-dube.github.io/dubplanetar/documentation/). La copie du dépôt reste [`documentation/index.html`](documentation/index.html).

Application de bureau pour visualiser les planètes, la Lune et le Soleil telles qu'elles apparaîtraient dans un télescope, avec les vraies tailles angulaires. Les planètes et la Lune montrent aussi leur phase, à l'instant choisi. Le Soleil suit l'heure de l'ordinateur.

On peut en outre :

- parcourir le **Système Solaire** en vue 3D (orbites, zoom, rotation, pan), voir les **comètes** proches du périhélie, et ouvrir le détail d'une planète ou d'une comète d'un clic ;
- regarder le **Système Terre-Lune** en 3D, avec les satellites artificiels (SGP4) à leur place géocentrique ;
- regarder les planètes et le Soleil **depuis une autre planète** que la Terre (la Lune reste vue de la Terre) ;
- ouvrir, par un double-clic, les **satellites** de Mars, Jupiter, Saturne, Uranus et Neptune, quand la vue est depuis la Terre ;
- consulter les **Éphémérides** (365 jours, visibles depuis vos coordonnées) : éclipses, conjonctions, occultations, comètes brillantes, ombres sur Jupiter ;
- suivre les **aurores boréales** (Kp, vent solaire, prévisions NOAA / GFZ) pour la position IP de l'ordinateur ;
- régler la **position de l'observateur** (géolocalisation IP, carte, ou coordonnées saisies) ;
- **grossir** la Lune et le Soleil à la molette (et les déplacer en glissant), puis revenir à la taille d'ouverture avec **Grossissement par défaut** ;
- choisir un **filtre solaire** (lumière visible, Hydrogène Alpha, Corona Hole, Magnétosphère) sur l'onglet Soleil.

Le dépôt GitHub : [Creations-Daniel-Dube/dubplanetar](https://github.com/Creations-Daniel-Dube/dubplanetar)

---

## Manuel de l'utilisateur (français)

La version illustrée, avec captures d'écran, est en ligne : [https://creations-daniel-dube.github.io/dubplanetar/documentation/](https://creations-daniel-dube.github.io/dubplanetar/documentation/). Dans le logiciel, le **?** rouge du menu ouvre cette page. Le texte ci-dessous reste la référence complète.

### Démarrage

Lancez le programme **dubPlanetar**. Une fenêtre s'ouvre : menu à gauche, ciel et vue à droite. Au premier démarrage, la vue **Système Solaire** est affichée avec la date et l'heure actuelles (arrondies à la minute).

La **position observateur** apparaît en bas du menu. Au lancement, le logiciel tente une géolocalisation IP (cache `%LOCALAPPDATA%/dubPlanetar/`, valable 7 jours). Elle sert aux tables d'**Éphémérides**, au fond d'étoiles topocentrique de la **Lune**, et à d'autres calculs liés au site. Les **Aurores Boréales** utilisent toujours la position IP de l'ordinateur, même si vous avez saisi des coordonnées à la main.

### Menu (colonne de gauche)

Sept entrées mènent aux parties du logiciel :

| Bouton | Rôle |
|--------|------|
| **Système Solaire** | Carte 3D du Système solaire (Soleil, planètes et comètes). |
| **Système Terre-Lune** | Terre, Lune et satellites artificiels, vue géocentrique 3D. |
| **Planètes à l'échelle** | Mercure à Neptune sur une même échelle en secondes d'arc. |
| **Lune** | La Lune seule, en grand sur tout l'écran, avec le fond d'étoiles. |
| **Soleil** | Le Soleil maintenant, à l'heure de l'ordinateur. |
| **Éphémérides** | Tables de 365 jours, visibles depuis vos coordonnées. |
| **Aurores Boréales** | Conditions et prévisions d'aurores pour le site IP. |

Sous ces boutons, le **?** rouge ouvre le [manuel illustré](https://creations-daniel-dube.github.io/dubplanetar/documentation/) dans le navigateur. Il faut une connexion Internet.

La **date**, l'**heure** et l'**animation** se règlent dans le bandeau en bas des écrans **Système Solaire**, **Système Terre-Lune**, **Planètes à l'échelle** et **Lune** (pas d'onglet dédié). L'onglet **Éphémérides** reprend la même horloge pour sa fenêtre de 365 jours.

En bas du menu, **Position observateur** affiche la ville (ou « Position manuelle ») et les coordonnées. **Modifier…** ouvre la fenêtre **Emplacement**.

### Position observateur

**Modifier…** ouvre **Emplacement** :

- Carte Terre (`geo_map_earth.jpg`, longitude −180° à gauche, 0° au centre). **Molette** ou **W** / **S** : zoom (jusqu'à ×16). **Glisser** ou **A** / **D** : déplacer. **Clic** : poser le point rouge. Les touches restent enfoncées pour un mouvement continu. Pendant une saisie (latitude, longitude), les lettres restent dans le champ.
- Boutons **−**, **+**, **Vue entière**.
- Champs **Latitude** (−90°…+90°) et **Longitude** (−180°…+180°), 4 décimales.
- **Appliquer** enregistre la position manuelle (cache local). **Géolocalisation IP** relance une recherche réseau. La croix ou **Échap** ferment la fenêtre.

### Vision réelle des objets

Case en haut de chaque écran (sauf **Aurores Boréales**, où elle est figée), et dans les fenêtres de détail / satellites. Décochée par défaut : les disques restent éclairés pour montrer le détail (phase, cartes, relief). Hors Vision réelle, les planètes sont nettement plus claires, et la Lune encore davantage. La fenêtre des satellites suit le même réglage.

Cochée, la luminosité suit la magnitude visuelle, dans l'esprit d'un télescope de 305 mm d'ouverture. Mercure et Vénus deviennent un reflet éblouissant : le côté jour sature, le halo suit le croissant et ne dessine pas un cercle autour du côté nuit. Les disques et le halo des planètes sont nettement retenus. La Lune en Vision réelle garde son rendu actuel. Sa régénération ne recalcule plus le halo pixel par pixel sur toute l'image agrandie. Mars reste rosée, et ses zones sombres restent lisibles. Jupiter, Saturne et la Lune sont très lumineux, mais les bandes et les mers ne disparaissent pas. Uranus est un disque vert pâle, Neptune un disque bleu plus sombre. Le trait bleu de l'axe du pôle disparaît s'il est affiché : ce n'est pas de la lumière.

Le fond juste derrière chaque disque imite le ciel terrestre à 45° N, avec la longitude du fuseau horaire de l'ordinateur. Loin du Soleil, la nuit, il est presque noir (Saturne à l'opposition). Près du Soleil, ou en plein jour, il devient clair (Mercure au crépuscule, Lune de jour). Depuis une autre planète, ce ciel ne s'applique pas : la Lune, elle, reste vue de la Terre.

Sur l'onglet **Soleil**, la Vision réelle montre un disque aveuglant dans un **ciel paysage** (~55°) avec bande d'horizon, le Soleil à ~15° au-dessus du sol. Depuis la **Terre** ou **Mars**, le ciel prend une teinte diurne et un halo atmosphérique. Depuis les autres planètes, le fond reste sombre.

Avec un filtre solaire autre que **Lumière visible**, et sur **Aurores Boréales**, la Vision réelle est désactivée.

### Date, heure et animation

Le bandeau bas est l'**horloge commune** des vues **Système Solaire**, **Système Terre-Lune**, **Planètes à l'échelle** et **Lune**. Tout ce que vous réglez ici s'applique en même temps à ces vues, et sert aussi de point de départ aux tables de l'onglet **Éphémérides** (fenêtre de 365 jours). L'onglet **Soleil** ne la suit pas : il reste à la date et à l'heure actuelles de l'ordinateur. **Aurores Boréales** n'utilise pas cette horloge.

**À droite — Date**

- Titre **Date**, puis **Heure** (0–23) et **Minute** (0–59).
- **Maintenant** : revient à la date et à l'heure locales du moment (minute tronquée).
- La ligne verte rappelle l'instant en **heure locale** et l'équivalent **UTC**.
- **Double-cliquez** cette ligne pour ouvrir un calendrier (mois français, grille lu…di) et changer le jour, le mois ou l'année (**−100** à **2500**). Un champ **AAAA-MM-JJ** permet une saisie directe (zéros optionnels, année négative possible) ; **OK** ou **Entrée** valident. Les jours invalides sont ajustés automatiquement.

**À gauche — Animation**

- **Reculer** recule, **− 1 fois** recule d'un seul saut, **Lecture** avance, **+ 1 fois** avance d'un seul saut, **Arrêt** fige l'instant dès le premier clic. Le sens en cours est en vert. Le premier pas part tout de suite, puis un pas toutes les 0,7 s, une fois l'image affichée.
- Pendant la préparation, **Génération en cours...** s'affiche au centre. L'image précédente reste visible, et Arrêt, le menu et la date restent utilisables.
- **Saut** : un nombre et une unité. Minutes de 1 à 60, heures de 1 à 24, jours de 1 à 365, mois de 1 à 12, années de 1 à 10. Sur **Système Terre-Lune**, l'unité **Secondes** (1 à 60) est aussi proposée, pour suivre les satellites. Le saut d'ouverture est de **1 jour**.
- L'heure et la minute ne changent pas pendant un saut en jours, mois ou années. Un 31 ramené dans un mois plus court tombe sur le dernier jour de ce mois.
- La lecture s'arrête à l'an **−100** et à l'an **2500**.
- Les onglets **Soleil**, **Éphémérides** et **Aurores Boréales** n'ont pas ce bandeau. Changer d'onglet n'arrête pas la lecture.

### Système Solaire

Vue **3D** du Système solaire à l'instant choisi, dessinée par le moteur graphique GPU. Le Soleil est une source de lumière au centre. De très loin, il se lit comme une étoile très brillante, de l'ordre de la magnitude −5 : noyau serré, halo court et quatre branches de diffraction, plus lumineuse que Vénus. Ce n'est plus un disque blanc. Dès que les orbites de la Terre et de Mars sont lisibles, le halo reste à l'intérieur. En zoomant, l'étoile se fond progressivement dans le disque solaire : les branches s'effacent et le noyau grandit sur plusieurs crans de molette. Le curseur **Luminosité Soleil** part de 8. Une planète qui passe devant le cache. Les planètes texturées, les anneaux et les comètes sont éclairés par cette lumière. Les comètes assez brillantes (magnitude ≤ 5) ont un noyau et des queues ; les plus faibles sont de petits points visibles, d'autant plus petits que la magnitude est faible. Étiquettes en français, fond d'étoiles du catalogue HYG (magnitude ≤ 8) sur la sphère céleste.

**Comètes**

Au démarrage, un fil d'arrière-plan charge le catalogue MPC **AllCometEls.txt** (cache `%LOCALAPPDATA%/dubPlanetar/`, rafraîchi s'il a plus de 7 jours). Sur **Système Solaire**, seules les comètes avec périhélie dans la fenêtre **[−3 mois, +12 mois]** autour de la date affichée (ou encore proches du Soleil, `r ≤ 8 UA`), hors fragments **SOHO**, sont dessinées, filtrées aussi par le curseur de magnitude et la case **Comète périodique** (décochée par défaut : les périodiques restent masquées). Un bandeau jaune **Traitement des comètes en cours...** apparaît tant que le catalogue n'est pas prêt. **Clic** sur une comète : fenêtre de détail (éléments orbitaux, distance, rendu agrandi).

En haut au centre : **recherche de comète** (catalogue hors SOHO, périhélie entre les années **−100** et **2500** — plage du calendrier). Tapez un nom ou une désignation, triez par **Nom** ou par **Périhélie** (récent → ancien), puis choisissez une entrée dans la liste : la date et l'heure du bandeau passent au jour du périhélie (l'animation s'arrête) et la vue se centre sur la comète (fenêtre de détail). La comète choisie reste dessinée même hors du filtre carte habituel ; les cases d'affichage et le curseur de magnitude sont ajustés pour qu'elle soit visible.

**Commandes**

- **Molette** ou **W** / **S** : zoom. **W** s'approche, **S** s'éloigne.
- **Bouton droit** + glisser : rotation (yaw / pitch). **Q** : rotation antihoraire. **E** : rotation horaire. **R** : rotation vers le haut. **F** : rotation vers le bas.
- **Bouton gauche** + glisser : pan. **A** / **D** : vers la gauche / vers la droite.
- Les touches restent enfoncées pour un mouvement continu. Le déplacement **A** / **D** et les rotations **Q** / **E** / **R** / **F** ralentissent quand le zoom rapproche un objet. Pendant la recherche de comète, les lettres restent dans le champ.
- **Clic** (sans glisser) sur une planète : ouvre une fenêtre **« {planète} vue depuis la Terre »** (phase, carte, anneaux le cas échéant, cases Vision réelle / Nord / Axe du pôle). Échap ferme la fenêtre.
- **Clic** sur une comète : ouvre sa fenêtre de détail.
- Case **Afficher les comètes** (cochée par défaut).
- Case **Orbites des planètes** (cochée par défaut). Les orbites des planètes sont gris clair. Décochée, elles disparaissent ; les planètes restent visibles.
- Case **Étiquettes planètes** (cochée par défaut) : noms du Soleil et des planètes. Décochée, ces noms disparaissent ; les objets restent visibles.
- Case **Orbites des comètes** (cochée par défaut). Les orbites des comètes sont bleu acier foncé. Décochée, elles disparaissent ; les comètes restent visibles. La case est inactive quand **Afficher les comètes** est décochée.
- Case **Étiquettes comètes** (cochée par défaut) : nom d'une comète si sa magnitude estimée est inférieure ou égale à 7. Décochée, ces noms disparaissent ; les comètes restent visibles. La case est inactive quand **Afficher les comètes** est décochée.
- Curseur **Magnitude ≤** (défaut 12 ; les comètes plus faibles que le seuil sont masquées).
- Curseur **Luminosité Soleil** (défaut 8 ; intensité du halo, et de près sa taille).
- Case **Comète périodique** (décochée par défaut), sur la ligne suivante, sous **Afficher les comètes**.
- **Grossissement par défaut** : revient au cadrage, pan et orientation d'ouverture (vue polaire écliptique).
- Barre d'échelle en UA.

Cette vue suit la date et l'animation du bandeau.

### Système Terre-Lune

Vue **3D géocentrique** : Terre et Lune texturées, éclairées, et un nuage de satellites artificiels propagés en SGP4 (repère J2000). Le sous-titre rappelle l'heure locale et le temps sidéral. L'ISS (NORAD 25544) est toujours gardée si elle passe le filtre courant.

Au premier passage, le logiciel télécharge les éléments CelesTrak (cache `%LOCALAPPDATA%/dubPlanetar/celestrak/`, rafraîchi s'ils ont plus de **12 heures**). Un bandeau jaune signale le téléchargement des éléments, ou des débris si le mode **Catalogue** est choisi. **Actualiser** force un nouveau téléchargement.

**Modes d'affichage**

| Mode | Contenu |
|------|---------|
| **Actifs** | Satellites actifs (défaut). Le curseur commence à **2 000** objets. |
| **Constellation** | Starlink, OneWeb, GPS, GLONASS, Galileo, BeiDou ou Stations. |
| **Catalogue** | Actifs plus objets analyste (étages, débris). |

**Commandes**

- **Molette** ou **W** / **S** : zoom (0,35× à 200×).
- **Bouton droit** + glisser : rotation. **Q** : antihoraire. **E** : horaire. **R** : vers le haut. **F** : vers le bas.
- **Bouton gauche** + glisser : pan. **A** / **D** : gauche, droite. Le pan et les rotations clavier ralentissent quand le zoom rapproche un objet.
- **Clic** sur un point : sélection. Encadré : nom, type, NORAD, altitude, inclinaison, époque et âge des éléments. L'orbite de l'objet sélectionné s'affiche en cyan.
- Recherche **Nom ou NORAD** : liste de résultats ; un choix centre la vue sur l'objet.
- Curseur **Nombre d'objets** (logarithmique, minimum 50 s'il y a assez d'objets).
- Case **Orbites** : orbites du nuage, seulement si le nombre affiché est ≤ **250**. Sinon : « nuage : 250 max ».
- Case **Étiquettes** : noms, seulement si le nombre affiché est ≤ **80**. L'objet survolé ou sélectionné garde son nom.
- **Grossissement par défaut** : revient au cadrage, pan et orientation d'ouverture (vue polaire).
- Barre d'échelle en kilomètres.

Couleurs des points : LEO blanc, MEO jaune, GEO rouge, HEO orange ; les débris sont plus sombres. L'orbite de la Lune est toujours tracée. Le bandeau d'animation de cet onglet propose aussi les **secondes**.

Cette vue suit la date et l'animation du bandeau. Les éléments trop anciens (époque > 7 jours) sont signalés.

### Planètes à l'échelle

Cette vue imite une page de revue d'astronomie : **toutes les planètes du Système solaire (Mercure à Neptune) au même instant**, avec une **échelle commune en secondes d'arc** («).

**En-tête**

- Titre, date et heure locales.
- Sous-titre selon l'orientation du Nord (voir ci-dessous).
- À droite : barre d'**échelle** graduée en secondes d'arc (par pas de 10″, jusqu'à 60″ ou moins si la fenêtre est étroite).

**Disposition**

- Ligne du haut : Mercure et Mars.
- Centre : Vénus (la plus grande sur l'écran).
- Ligne du bas : Jupiter, Saturne, Uranus, Neptune.

**Sous chaque disque**

- Nom de la planète ;
- **Diamètre** en secondes d'arc ;
- **Pourcentage éclairé** (0 % = noir total, 100 % = disque entièrement au Soleil).

**Rendu visuel**

- Phase solaire : le côté jour est éclairé par le Soleil, le limbe s'assombrit un peu, le terminateur est adouci. Le côté nuit disparaît dans le ciel, sauf la Terre vue depuis une autre planète : la Lune y laisse une lumière cendrée faible. Les cornes de Vénus s'allongent un peu en croissant.
- Trait bleu : **axe du pôle nord** de la planète (si la case est cochée).
- **Saturne** et les autres mondes à anneaux : anneaux inclus lorsque l'inclinaison le permet ; ombre portée simplifiée sur les anneaux à certains angles.
- Sans photo personnelle : couleur unie typique de la planète.
- Avec photo (voir « Images optionnelles ») : carte en projection équatoriale, nord en haut sur la carte.

**Cases à cocher**

- **Nord vers le bas** — décochée (par défaut) : le Nord est vers le haut (convention carte / photographie). Cochée : comme dans un télescope astronomique inversé, le Nord est vers le bas ; les textes restent lisibles.
- **Axe du pôle** — décochée par défaut. Cochée : dessine le trait bleu de l'axe.

**Liste — Vu depuis**

- Par défaut : **la Terre**. Mercure à Neptune gardent leurs places.
- Une autre planète : la vue est celle qu'on aurait depuis cette planète. Elle quitte l'écran et **la Terre** occupe sa case, avec le diamètre, la phase et l'orientation recalculés.
- Le même choix vaut pour l'onglet **Soleil**. La Lune, elle, reste vue de la Terre.

**Survol de la souris**

Passez la souris sur un disque pour un encadré détaillé : distance en unités astronomiques, diamètre, % éclairé, angle de phase, latitude sous l'observateur, orientation du pôle, angle du limbe éclairé. Si les satellites sont disponibles : **Double-clic : satellites**.

**Double-clic — satellites**

Seulement quand **Vu depuis** est la Terre. Un double-clic sur Mars, Jupiter, Saturne, Uranus ou Neptune ouvre une fenêtre. Mercure et Vénus n'ont pas de satellites : le double-clic ne fait rien.

La planète est dessinée comme dans la grille (phase, carte, anneaux, axe si demandé). Le fond du champ montre les **étoiles** du catalogue HYG jusqu'à la magnitude 8, projetées dans le même plan céleste. Autour, les satellites les plus lumineux sont à leur place réelle, vue de la Terre :

| Planète | Satellites |
|---------|------------|
| Mars | Phobos, Déimos |
| Jupiter | Io, Europe, Ganymède, Callisto |
| Saturne | Téthys, Dioné, Rhéa, Titan, Japet |
| Uranus | Miranda, Ariel, Umbriel, Titania, Obéron |
| Neptune | Triton (les autres sont trop faibles) |

Le champ de départ contient l'orbite la plus large : les lunes sont alors des points, classés par magnitude. La molette, ou **W** / **S**, zoome sans changer les écarts ni les diamètres. **A** / **D** déplacent la vue. Dès qu'un satellite fait au moins trois pixels (surtout les lunes de Jupiter, et Titan), il devient un petit disque avec sa phase. Une lune derrière la planète, ou dans son ombre, disparaît. Sur Jupiter et Saturne, l'ombre de la lune est dessinée sur le disque quand elle tombe du côté visible. Au-delà de la magnitude 16, le point n'est plus tracé.

La fenêtre suit la date et l'animation. Elle reprend les cases **Vision réelle des objets**, **Nord vers le bas** et **Axe du pôle**. La croix ou Échap ferment la fenêtre. Changer **Vu depuis** la ferme aussi.

### Lune

Même date et heure que les planètes, mais **un seul disque**, aussi grand que le cadre le permet. Une Lune de **35′** le remplit ; plus elle est loin, plus le disque rétrécit (super-Lune près du périgée, plus petite à l'apogée). Le fond montre les **étoiles** du catalogue HYG, alignées sur la Lune vue du site observateur (topocentrique dès que les coordonnées sont connues).

**En-tête** : titre, date, cases **Nord vers le bas** et **Axe du pôle**. Pendant la molette, un cercle vert suit le zoom ; l'image détaillée n'est recalculée qu'à l'arrêt.

**Sous le disque** : nom, diamètre en **minutes d'arc** (′), pourcentage éclairé. Le côté non éclairé par le Soleil reste visible en lumière cendrée, plus nette près de la nouvelle Lune, quand la Terre éclaire cette face. Hors Vision réelle, le disque est nettement plus clair. La Vision réelle de la Lune garde le même rendu, et le disque se reconstruit sans l'attente du halo plein format.

**Grossissement** : la molette, le pavé tactile (pointeur sur l'image) ou **W** / **S** agrandit le disque jusqu'à **huit fois** la taille d'ouverture. On ne peut pas le rendre plus petit que cette taille (une Lune de 35′ qui remplit le cadre, ou plus petite si elle est loin). **Glisser** ou **A** / **D** déplace l'image dans le cadre. Le glisser garde aussi le déplacement vertical. Le cercle vert suit aussi le zoom clavier ; l'image détaillée n'est recalculée qu'à l'arrêt. Le bouton **Grossissement par défaut**, à droite, revient à cette taille et recentre ; il est inactif quand on y est déjà. Le grossissement reste si vous changez d'onglet. En Vision réelle, le zoom reste stable (plus de « coches » / sauts).

**Relief (optionnel)** : si une carte de hauteur `moon_bump` est présente (voir ci-dessous), les crêtes et pentes sont un peu plus claires ou plus sombres selon l'angle du Soleil — surtout près du **terminateur**. Ce n'est pas une simulation d'ombres portées au fond des cratères.

**Survol** : distance en kilomètres, diamètre en minutes d'arc, % éclairé, phase, latitude sous-terrestre.

Depuis **Éphémérides**, un clic sur une occultation **Lune – étoile** ouvre cet onglet **5 minutes avant** l'immersion, avec le nom de l'étoile (HIP) et le saut d'animation en **secondes** (30 s).

### Soleil

Cet onglet **ne suit pas** la date des autres vues. Il affiche toujours le Soleil pour **l'heure actuelle de l'ordinateur**. Il n'a pas de bandeau d'animation.

**Filtres**

Liste **Filtre** :

| Filtre | Source |
|--------|--------|
| **Lumière visible** | SDO/HMI continuum (disque isolé, légende retirée) |
| **Type Hydrogène Alpha** | SDO AIA 304 (cadre + couronne) |
| **Corona Hole** | GOES/SUVI 195 (repli SDO 193) |
| **Magnétosphère** | SDO HMIBC |

Avec un filtre autre que **Lumière visible**, la **Vision réelle** et **Vu depuis** sont désactivés : la vue est forcée depuis la Terre.

**Hors Vision réelle**

À chaque lancement (ou changement de filtre), le logiciel télécharge l'image correspondante et n'en garde que le disque utile. Le Soleil n'a pas de phase : le cercle est toujours entier. Sa taille à l'écran suit la **vraie distance entre l'observateur et le Soleil**, avec le Soleil vu de **Mercure** comme référence : ce disque remplit le cadre, et les autres planètes sont plus petites dans le même rapport. Le texte sous le disque garde le diamètre réel en minutes d'arc. Depuis la Terre, il est un peu plus grand début janvier, au périhélie, qu'au début juillet, à l'aphélie (environ 3 %). Depuis Neptune le disque devient très petit. La photo reste celle vue de la Terre : seule la taille change.

**Vision réelle**

L'échelle change : le cadre imite un **champ paysage d'environ 55°**, avec une bande de sol / horizon sous le ciel (fichier optionnel `{planète}_horizon`, sinon une teinte unie). Le Soleil (rendu aveuglant) est placé à **environ 15° au-dessus de l'horizon**, assez haut pour que même vu de Mercure le disque reste entièrement au-dessus. Sa taille suit alors `largeur × (diamètre angulaire / FOV)`, ce qui rend visible la différence Mercure / Terre / planètes lointaines « dans le ciel ».

La molette, ou **W** / **S**, **rétrécit le champ** (55° / zoom) et grossit le Soleil dans le paysage, sans dépasser **trente-deux fois**. Le zoom est **ancré sur le Soleil** : sa position à l'écran reste celle de l'ouverture ; c'est l'horizon qui descend quand on grossit (il ne sort plus du cadre). **Glisser** ou **A** / **D** déplace le paysage. Le glisser garde aussi le déplacement vertical. Depuis la Terre ou Mars, ciel diurne teinté et halo atmosphérique.

La liste **Vu depuis** est la même que dans **Planètes à l'échelle** (disponible en lumière visible).

**Grossissement** : même geste que pour la Lune (molette, **W** / **S**, glisser, **A** / **D**), et le même bouton **Grossissement par défaut** (zoom + pan). Hors Vision réelle, la taille d'ouverture est celle du paragraphe Mercure. La photo SDO n'est utilisée que hors Vision réelle : le zoom l'agrandit, il n'en fabrique pas une plus fine.

**En-tête** : titre, heure de l'ordinateur, origine de l'image, case **Nord vers le bas** (rotation de 180°, les textes restent lisibles). Le sous-titre rappelle : molette ou **W** / **S** pour zoomer, glisser ou **A** / **D** pour déplacer.

**Sous le disque** : nom, diamètre en **minutes d'arc** (′), distance en unités astronomiques ; en Vision réelle, la magnitude visuelle aussi.

Si le réseau manque, la dernière image enregistrée est réaffichée. Sans aucune image en réserve, un disque uni de secours prend la place, à la même échelle.

### Éphémérides

Tables sur **365 jours** à partir de l'horloge commune, pour les événements **visibles depuis vos coordonnées**. L'en-tête reprend Date / Heure / Minute / **Maintenant**. Recalcul au premier accès, si le **jour** change, ou si la position observateur change. Changer seulement l'heure ou la minute ne relance pas le calcul. Pendant une popup d'événement, le jour d'origine des tables reste figé.

Le calcul tourne en arrière-plan : les autres onglets restent utilisables. Un message **Calcul en cours** indique l'étape. Sans coordonnées, les tables restent vides.

Les dates soulignées sont cliquables : elles ouvrent une **popup** d'animation (éclipse, conjonction, occultation planète, comète, ombre jovienne). La popup a son propre bandeau **Reculer / − 1 fois / Lecture / + 1 fois / Arrêt**, avec un saut en **secondes**, **minutes** ou **heures**, et l'heure affichée à la seconde. Dans la vue, **W** / **S** zooment. Sur une conjonction, une occultation ou les satellites de Jupiter, **A** / **D** déplacent aussi.

Disposition des cases :

| Rangée | Tables |
|--------|--------|
| 1 | **Éclipses lunaires** (type, magnitude, pénombre) · **Éclipses solaires** (type, % du Soleil, altitude) |
| 2 | **Conjonctions Planète – Planète** · **Occultations (Lune–Planète / Planète–Planète)** · **Comètes proches du périhélie (mag ≤ 5)** |
| 3 | **Conjonctions Lune – Planète** · **Occultations Lune – Étoiles (mag ≤ 4)** · **Ombres de satellites sur Jupiter** |

Les deux tables de conjonctions ont un seuil **Séparation max** : boutons 1° / 5° / 10°, ou une valeur de 0,5° à 15°. Défaut : 5°.

Un clic sur une **occultation Lune – étoile** n'ouvre pas la popup : il bascule vers l'onglet **Lune**, 5 minutes avant l'immersion, avec l'étoile étiquetée.

### Aurores Boréales

Fond rouge nuit. Cet onglet suit l'**heure actuelle** et la **position IP de l'ordinateur uniquement** (une position manuelle du menu n'est pas utilisée). La case **Vision réelle** est désactivée. Pas de bandeau d'animation.

**À gauche — Présentement**

- Pourcentage d'aurore au zénith (**overhead**) et à l'**horizon**.
- Jauges du **vent solaire** (DSCOVR / RTSW) : vitesse (km/s), **Bz** (nT, une valeur négative est favorable), densité (/cm³), Bt (nT).
- Indice **Kp** : maintenant, et dans environ 1 heure.
- **Prévisions Kp** sur 1, 2 ou 3 jours : heure locale, Kp, type (observé / estimé / prévu).

**À droite — Historique 3 derniers jours**

Graphiques Bz, Bt, Kp, Hp30 (GFZ), vitesse, densité et température du plasma. Molette / glisser dans un graphique pour zoomer et déplacer. Le pointeur sur un graphique, **W** / **S** zooment et **A** / **D** déplacent ce graphique.

Les données viennent de **NOAA SWPC** et **GFZ**. Elles se rafraîchissent périodiquement. En bas, des liens : AURORASPOTTER, AURORASPOTTER GLOBE, NOAA 30 Minutes Forecast, Live Aurora Map.

### Images optionnelles

Vous pouvez enrichir l'affichage en plaçant des fichiers image dans le dossier **`assets/textures`** à côté du programme (ou du dossier de travail habituel). Des cartes peuvent déjà s'y trouver.

| Fichier | Corps |
|---------|--------|
| `mercury.png`, `venus.png`, `mars.png` | Planètes |
| `jupiter.png`, `saturn.png`, `uranus.png`, `neptune.png` | Planètes |
| `earth.png` | Terre (même cadrage que les autres planètes) |
| `moon.png` | Lune (carte équatoriale, nord en haut) |
| `io.png`, `europa.png`, `ganymede.png`, `callisto.png` | Lunes galiléennes (fenêtre satellites) |
| `mercury_horizon.png` … `neptune_horizon.png`, `earth_horizon.png` | Bande sol / horizon (Vision réelle Soleil) |
| `geo_map_earth.jpg` | Carte de la fenêtre **Emplacement** |

Formats acceptés : **PNG** ou **JPEG**. Les planètes utilisent la longitude 0° **à gauche** de l'image ; la Lune place la longitude 0° **au centre** (face principale au milieu). La carte d'emplacement : longitude −180° à gauche, 0° au centre, nord en haut.

**Horizon Soleil (optionnel)** : image de **sol seulement**, le **haut** de l'image = ligne d'horizon (pas de ciel dans le fichier). Utilisée uniquement en Vision réelle sur l'onglet Soleil ; sans fichier, une teinte dérivée de l'albédo de la planète remplace la bande.

**Relief lunaire (optionnel)** : `moon_bump.png` (ou `.jpg`), en **niveaux de gris**, **plus clair = plus haut**, même cadrage que `moon.png`. Sans ce fichier, la Lune reste lisse à part le terminateur.

Après avoir ajouté ou remplacé une image, **changez de minute ou cliquez dans la vue** pour forcer un nouvel affichage.

### Limites connues

- Un seul instant à la fois (pas de comparaison entre plusieurs dates).
- Les comètes viennent du catalogue MPC courant (éléments képlériens deux-corps, sans forces non-gravitationnelles). Pas d'astéroïdes. Les satellites planétaires montrés sont les plus lumineux de chaque planète ; Neptune n'affiche que Triton.
- Les satellites artificiels utilisent SGP4 et des éléments CelesTrak ; l'erreur croît loin de l'époque. Ce n'est pas un suivi d'observation au dixième de seconde près.
- Leur place est celle d'un atlas amateur (environ une minute d'arc), pas une éphéméride de sonde.
- Les tables d'éphémérides sont des prévisions amateurs pour un site, pas un almanach professionnel. Une position IP n'est pas un GPS d'observatoire.
- Les photos des planètes et de la Lune sont des cartes fixes, sans météo. Sur Jupiter, la Grande Tache rouge suit sa longitude Système II (service JGRS de l'IMCCE) ; le reste de la photo ne change pas. Sans réseau, la dernière longitude enregistrée sert, sinon une dérive de secours.
- L'image du Soleil est le dernier cliché du filtre choisi disponible au moment du téléchargement (souvent différé de quelques minutes), pas une reconstitution pour une date passée. Depuis une autre planète, cette photo ne tourne pas pour montrer l'hémisphère solaire qui lui fait face.
- Les prévisions d'aurores dépendent des flux NOAA / GFZ du moment ; une coupure réseau laisse les dernières valeurs, ou un écran d'attente.
- L'éclairage du relief lunaire accentue les pentes ; il ne calcule pas les ombres profondes dans les cratères.
- Le grossissement de la Lune et du Soleil ne descend pas sous la taille d'ouverture. Très poussé, il adoucit l'image : il n'ajoute pas de détails absents de la carte lunaire ou de la photo SDO.
- Calculs pensés pour les usages amateurs (années −100 à 2500) ; ce n'est pas un outil professionnel de mission spatiale.

### Aide rapide

1. Réglez **Position observateur** si besoin (**Modifier…**).
2. Ouvrez **Système Solaire** pour la carte 3D ; cliquez une planète pour son détail depuis la Terre.
3. Ouvrez **Système Terre-Lune** pour la Terre, la Lune et les satellites artificiels.
4. Réglez la **Date** / **Heure** dans le bandeau (ou **Maintenant**), ou double-cliquez pour le calendrier.
5. Ouvrez **Planètes à l'échelle** pour comparer les tailles et phases.
6. Ouvrez **Lune** pour le détail lunaire et le fond d'étoiles.
7. Ouvrez **Soleil** pour le disque du moment ; choisissez un **Filtre** si besoin.
8. Ouvrez **Éphémérides** et cliquez une date pour animer l'événement.
9. Ouvrez **Aurores Boréales** pour Kp, vent solaire et prévisions du site IP.
10. Cochez ou décochez **Nord vers le bas** et **Axe du pôle** selon votre habitude.
11. Cochez **Vision réelle des objets** pour une luminosité et un ciel proches de l'oculaire.
12. Dans **Animation**, choisissez le saut, puis **Lecture**, **Reculer**, **+ 1 fois** ou **− 1 fois**.
13. Sur **Lune** ou **Soleil**, la molette ou **W** / **S** grossit, le glisser ou **A** / **D** déplace. **Grossissement par défaut** retrouve la taille d'ouverture. Sur **Système Solaire** et **Système Terre-Lune**, **Q** / **E** tournent la vue dans le plan, **R** / **F** la basculent vers le haut ou vers le bas.
14. Dans **Planètes à l'échelle**, choisissez **Vu depuis**, ou double-cliquez une planète pour ses satellites.

---

## User manual (English)

### Getting started

Open **dubPlanetar**. The window has a left-hand menu and a main sky view. On first launch, the **Système Solaire** (*Solar System*) tab is shown with the current local date and time (rounded to the minute).

**Position observateur** (*observer site*) sits at the bottom of the menu. At launch the app tries IP geolocation (cached under `%LOCALAPPDATA%/dubPlanetar/`, valid 7 days). That site is used for **Éphémérides** tables, the topocentric star field on **Lune**, and other site-based calculations. **Aurores Boréales** always uses the computer's IP location, even if you typed coordinates by hand.

You can browse the **Solar System** in 3D, inspect the **Earth–Moon system** with artificial satellites, view the planets and the Sun **from another planet** (the Moon stays as seen from Earth), open a planet's **moons** with a double-click when the view is from Earth, read **365-day ephemerides**, follow **auroras**, **magnify** and pan the Moon or the Sun, and pick a **solar filter** on the Soleil tab. **Grossissement par défaut** restores the opening framing.

### Left menu

| Button | Purpose |
|--------|---------|
| **Système Solaire** | 3D map of the Solar System (Sun, planets, and comets). |
| **Système Terre-Lune** | Earth, Moon, and artificial satellites, geocentric 3D. |
| **Planètes à l'échelle** | Mercury through Neptune on one arcsecond scale. |
| **Lune** | The Moon alone, large on screen, with the star field. |
| **Soleil** | The Sun right now, on the computer's clock. |
| **Éphémérides** | 365-day tables of events visible from your site. |
| **Aurores Boréales** | Aurora conditions and forecasts for the IP site. |

Below those buttons, the red **?** opens the [illustrated manual](https://creations-daniel-dube.github.io/dubplanetar/documentation/) in the browser. This needs an Internet connection.

**Date**, **time**, and **animation** live in the bottom bar on **Système Solaire**, **Système Terre-Lune**, **Planètes à l'échelle**, and **Lune**. **Éphémérides** uses the same clock as the start of its 365-day window.

At the bottom of the menu, **Position observateur** shows the city (or “Position manuelle”) and the coordinates. **Modifier…** opens **Emplacement**.

### Observer site

**Modifier…** opens **Emplacement**:

- Earth map (`geo_map_earth.jpg`, longitude −180° on the left, 0° at the centre). **Wheel** or **W** / **S**: zoom (up to ×16). **Drag** or **A** / **D**: pan. **Click**: place the red marker. Hold a key for continuous motion. While a latitude or longitude field is being edited, letters stay in that field.
- Buttons **−**, **+**, **Vue entière**.
- **Latitude** (−90°…+90°) and **Longitude** (−180°…+180°), four decimals.
- **Appliquer** saves a manual site (local cache). **Géolocalisation IP** runs a fresh network lookup. The close box or **Escape** dismisses the window.

### Real view of objects

Checkbox at the top of every screen except **Aurores Boréales** (locked there), and in the detail / satellite windows. Unchecked by default: disks stay exposed so phase, maps, and relief remain visible. Outside Real vision, planets are clearly brighter, and the Moon brighter still. The satellite window uses the same setting.

Checked, brightness follows visual magnitude, in the spirit of a 305 mm telescope. Mercury and Venus become a glare: the day side saturates, and the halo follows the crescent instead of drawing a circle around the night side. Planet disks and their halo are clearly restrained. The Moon in Real vision keeps its current look, and the disk rebuilds without the full-size halo wait. Uranus and Neptune stay visible, dimmer, and keep their color. The blue pole axis is hidden when shown: it is not light.

The patch behind each disk imitates the terrestrial sky at 45° N, using the longitude of the computer's time zone. Far from the Sun at night it is nearly black (Saturn at opposition). Close to the Sun, or in daytime, it turns bright (Mercury in twilight, the Moon by day). From another planet that sky is not applied; the Moon stays as seen from Earth.

On the **Soleil** tab, Vision réelle shows a blinding disk in a **landscape sky** (~55°) with a horizon strip, the Sun about 15° above the ground. From **Earth** or **Mars**, the sky takes a daytime tint and an atmospheric haze. From other planets the background stays dark.

With any solar filter other than **Lumière visible**, and on **Aurores Boréales**, Real vision is disabled.

### Date, time, and animation

The bottom bar is the **shared clock** for **Système Solaire**, **Système Terre-Lune**, **Planètes à l'échelle**, and **Lune**. Whatever you set here applies at once to those views, and is also the start of the **Éphémérides** 365-day tables. The **Soleil** tab ignores it and stays on the computer's current date and time. **Aurores Boréales** does not use this clock.

**Right — Date**

- Section **Date**, then **Heure** (0–23) and **Minute** (0–59).
- **Maintenant** (*Now*): reset to current local time (minute truncated).
- The green line shows **local time** and **UTC**.
- **Double-click** that line to open a calendar (French months, Mon…Sun grid) and change day, month, or year (**−100** to **2500**). An **AAAA-MM-JJ** field accepts direct entry (optional zeros, negative years allowed); **OK** or **Enter** apply it. Invalid dates are clamped automatically.

**Left — Animation**

- **Reculer** plays backward, **− 1 fois** steps backward once, **Lecture** plays forward, **+ 1 fois** steps forward once, **Arrêt** stops on the first click. The active direction is green. The first step is immediate, then one step every 0.7 s once the picture is on screen.
- While a picture is prepared, **Génération en cours...** appears in the center. The previous picture stays up, and Stop, the menu, and the date stay usable.
- **Saut**: a count and a unit. Minutes 1–60, hours 1–24, days 1–365, months 1–12, years 1–10. On **Système Terre-Lune**, **Secondes** (1–60) is also offered, to follow satellites. The opening step is **1 day**.
- Hour and minute stay put during a day, month, or year step. A day that does not exist in the target month lands on the last day of that month.
- Playback stops at year **−100** and year **2500**.
- **Soleil**, **Éphémérides**, and **Aurores Boréales** have no bar. Switching tabs does not stop playback.

### Solar System

**3D** view of the Solar System at the chosen instant, drawn by the GPU graphics engine. The Sun is a light source at the centre. From far away it reads as a very bright star, around magnitude −5: tight core, short halo, and four diffraction spikes, brighter than Venus. It is no longer a white disk. Once the orbits of Earth and Mars are readable, the halo stays inside them. Zooming in melts the star gradually into the solar disk: the spikes fade and the core grows over several wheel notches. The **Luminosité Soleil** slider starts at 8. A planet passing in front hides it. Textured planets, rings, and comets are lit by that light. Bright enough comets (magnitude ≤ 5) show a nucleus and tails; fainter ones are small visible points, smaller as the magnitude fades. French labels, HYG stars (magnitude ≤ 8) on the celestial sphere.

**Comets**

At launch a background thread loads the MPC **AllCometEls.txt** catalog (cached under `%LOCALAPPDATA%/dubPlanetar/`, refreshed if older than 7 days). On **Système Solaire**, only comets with perihelion in **[−3 months, +12 months]** around the displayed date (or still near the Sun, `r ≤ 8 AU`), excluding **SOHO** fragments, are drawn — also filtered by the magnitude slider and the **Comète périodique** checkbox (off by default: periodics stay hidden). A yellow banner **Traitement des comètes en cours...** shows while the catalog loads. **Click** a comet for its detail window.

At the top centre: **comet search** (catalog excluding SOHO, perihelion between years **−100** and **2500** — the calendar range). Type a name or designation, sort by **Nom** or **Périhélie** (newest first), then pick an entry: the bar date jumps to perihelion day (animation stops) and the view centres on that comet (detail window). The chosen comet stays drawn even outside the usual map filter; display checkboxes and the magnitude slider are adjusted so it remains visible.

**Controls**

- **Scroll wheel** or **W** / **S**: zoom. **W** moves closer, **S** moves away.
- **Right-drag**: rotate (yaw / pitch). **Q**: counterclockwise. **E**: clockwise. **R**: rotate up. **F**: rotate down.
- **Left-drag**: pan. **A** / **D**: left / right.
- Hold a key for continuous motion. Pan **A** / **D** and rotations **Q** / **E** / **R** / **F** slow down as zoom brings an object closer. While the comet search field is focused, letters stay in that field.
- **Click** (no drag) on a planet: opens **« {planet} vue depuis la Terre »** (phase, map, rings when applicable, Real vision / North / Pole-axis checkboxes). Escape closes it.
- **Click** a comet: opens its detail window.
- **Afficher les comètes** (on by default).
- **Orbites des planètes** (on by default). Planet orbits are light gray. Unchecked, the orbits hide and the planets stay visible.
- **Étiquettes planètes** (on by default): names of the Sun and the planets. Unchecked, those names hide and the objects stay visible.
- **Orbites des comètes** (on by default). Comet orbits are dark steel blue. Unchecked, the orbits hide and the comets stay visible. The box is disabled while **Afficher les comètes** is unchecked.
- **Étiquettes comètes** (on by default): a comet name when its estimated magnitude is 7 or brighter. Unchecked, those names hide and the comets stay visible. The box is disabled while **Afficher les comètes** is unchecked.
- **Magnitude ≤** slider (default 12; fainter comets are hidden).
- **Luminosité Soleil** slider (default 8; halo intensity, and close up its size).
- **Comète périodique** (off by default), on the next line, under **Afficher les comètes**.
- **Grossissement par défaut**: restores opening zoom, pan, and orientation (top-down ecliptic).
- Scale bar in AU.

This view follows the shared date and animation bar.

### Earth–Moon system

**Geocentric 3D** view: textured, lit Earth and Moon, plus a cloud of artificial satellites propagated with SGP4 (J2000 frame). The subtitle shows local time and sidereal time. The ISS (NORAD 25544) is always kept if it passes the current filter.

On first use the app downloads CelesTrak elements (cache `%LOCALAPPDATA%/dubPlanetar/celestrak/`, refreshed if older than **12 hours**). A yellow banner reports the orbital-element download, or debris when **Catalogue** is selected. **Actualiser** forces a new download.

**Display modes**

| Mode | Contents |
|------|----------|
| **Actifs** | Active satellites (default). The slider starts at **2,000** objects. |
| **Constellation** | Starlink, OneWeb, GPS, GLONASS, Galileo, BeiDou, or Stations. |
| **Catalogue** | Actives plus analyst objects (rocket bodies, debris). |

**Controls**

- **Scroll wheel** or **W** / **S**: zoom (0.35× to 200×).
- **Right-drag**: rotate. **Q**: counterclockwise. **E**: clockwise. **R**: up. **F**: down.
- **Left-drag**: pan. **A** / **D**: left, right. Keyboard pan and rotations slow down as zoom brings an object closer.
- **Click** a dot: select it. Card: name, type, NORAD, altitude, inclination, epoch, and element age. The selected orbit is drawn in cyan.
- Search **Nom ou NORAD**: hit list; a pick centres the view on that object.
- **Nombre d'objets** slider (logarithmic, minimum 50 when enough objects exist).
- **Orbites**: cloud orbits, only when the shown count is ≤ **250**. Otherwise: “nuage : 250 max”.
- **Étiquettes**: names, only when the shown count is ≤ **80**. A hovered or selected object still keeps its name.
- **Grossissement par défaut**: restores opening zoom, pan, and orientation (polar view).
- Scale bar in kilometres.

Dot colours: LEO white, MEO yellow, GEO red, HEO orange; debris is darker. The Moon's orbit is always drawn. This tab's animation bar also offers **seconds**.

This view follows the shared date and animation bar. Elements older than 7 days are flagged.

### Planets at scale

All **major planets (Mercury to Neptune) at one instant**, on a **common scale in arcseconds** (″), similar to a magazine star chart.

**Header**

- Title, local date and time.
- Subtitle for north orientation (below).
- **Scale bar** on the right in arcseconds (10″ steps, up to 60″ or less on narrow windows).

**Layout**

- Top row: Mercury and Mars.
- Middle: Venus (largest on screen).
- Bottom row: Jupiter, Saturn, Uranus, Neptune.

**Under each disk**

- Planet name;
- **Diameter** in arcseconds;
- **Illuminated fraction** in percent.

**Appearance**

- Solar phase: the day side is lit by the Sun, the limb darkens a little, the terminator is softened. The night side disappears into the sky, except Earth seen from another planet, where the Moon leaves a faint earthshine. Venus horns stretch a little in a crescent.
- Blue line: planet **north pole axis** (when the checkbox is on).
- **Saturn** and other ringed worlds: rings when geometry allows; simplified ring shadow at some angles.
- Without custom images: solid representative colors.
- With custom maps: equirectangular texture, north up on the map.

**Checkboxes**

- **Nord vers le bas** (*North down*) — unchecked (default): north at the top. Checked: north at the bottom, as in many astronomical telescopes; labels stay upright.
- **Axe du pôle** (*Pole axis*) — off by default. On: draws the blue axis line.

**List — Vu depuis** (*Seen from*)

- Default: **Earth**. Mercury through Neptune keep their usual places.
- Another planet: the view is from that planet. It leaves the screen and **Earth** takes its cell, with diameter, phase, and orientation recomputed.
- The same choice applies to the **Soleil** tab. The Moon stays as seen from Earth.

**Mouse hover**

Tooltip on each disk: distance (AU), diameter, illuminated %, phase angle, sub-observer latitude, pole position angle, bright-limb angle. When moons are available: **Double-clic : satellites**.

**Double-click — satellites**

Only when **Vu depuis** is Earth. Double-click Mars, Jupiter, Saturn, Uranus, or Neptune to open a window. Mercury and Venus have no moons, so the double-click does nothing.

The planet is drawn as on the grid (phase, map, rings, axis if requested). The field background shows **stars** from the HYG catalog down to magnitude 8, projected in the same celestial plane. Around the planet, the brightest moons sit at their true places as seen from Earth:

| Planet | Satellites |
|--------|------------|
| Mars | Phobos, Deimos |
| Jupiter | Io, Europa, Ganymede, Callisto |
| Saturn | Tethys, Dione, Rhea, Titan, Iapetus |
| Uranus | Miranda, Ariel, Umbriel, Titania, Oberon |
| Neptune | Triton (the others are too faint) |

The opening field contains the widest orbit, so the moons are points ranked by magnitude. The scroll wheel, or **W** / **S**, zooms without changing separations or diameters. **A** / **D** pan the view. Once a moon is at least three pixels across (mainly Jupiter's moons, and Titan), it is drawn as a small disk with its phase. A moon behind the planet, or in its shadow, disappears. On Jupiter and Saturn the moon's shadow is drawn on the disk when it falls on the visible face. Fainter than magnitude 16, the point is not drawn.

The window follows the date and the animation. It uses **Vision réelle des objets**, **Nord vers le bas**, and **Axe du pôle**. The close box or Escape dismisses it. Changing **Vu depuis** closes it too.

### Moon

Same date and time as the planets, with a **single disk** as large as the frame allows. A Moon of **35′** fills it; a more distant Moon is drawn smaller (a supermoon near perigee, a smaller one at apogee). The field shows HYG **stars**, aligned on the Moon as seen from the observer site (topocentric once coordinates are known).

**Header**: title, date, **Nord vers le bas** and **Axe du pôle** checkboxes. While the wheel moves, a green circle follows the zoom; the detailed image is rebuilt only when the gesture stops.

**Labels**: name, diameter in **arcminutes** (′), illuminated %.

**Magnification**: with the pointer over the picture, the scroll wheel or trackpad, or **W** / **S**, enlarges the disk up to **eight times** the opening size. It cannot be drawn smaller than that size. **Drag** or **A** / **D** pans within the frame. Drag still pans vertically. The green circle also follows keyboard zoom; the detailed image is rebuilt only when the gesture stops. **Grossissement par défaut** returns to that size and recenters; it is inactive when you are already there. The magnification is kept if you switch tabs. In Vision réelle, zoom stays stable (no stuttering jumps).

**Optional relief**: with a grayscale height map `moon_bump` (see below), slopes catch sunlight near the **terminator** more strongly. This is slope shading, not ray-traced crater shadows.

**Hover**: distance (km), diameter (′), illuminated %, phase, sub-Earth latitude.

From **Éphémérides**, a click on a **Moon–star** occultation opens this tab **5 minutes before** immersion, with the star name (HIP) and the animation step in **seconds** (30 s).

### Sun

This tab **does not follow** the date used by the other views. It always shows the Sun for the **computer's current time**. It has no animation bar.

**Filters**

**Filtre** list:

| Filter | Source |
|--------|--------|
| **Lumière visible** | SDO/HMI continuum (disk isolated, caption removed) |
| **Type Hydrogène Alpha** | SDO AIA 304 (full frame + corona) |
| **Corona Hole** | GOES/SUVI 195 (SDO 193 fallback) |
| **Magnétosphère** | SDO HMIBC |

With any filter other than **Lumière visible**, **Vision réelle** and **Vu depuis** are disabled and the viewpoint is forced to Earth.

**Outside Vision réelle**

On each launch (or filter change) the app downloads the matching image and keeps the useful disk. The Sun has no phase, so the circle is always full. Its on-screen size follows the **true distance from the chosen planet to the Sun**, with the Sun as seen from **Mercury** as the reference: that disk fills the frame, and the other planets are smaller in the same ratio. The caption under the disk keeps the real diameter in arcminutes. From Earth it is slightly larger in early January, at perihelion, than in early July, at aphelion (about 3%). From Neptune the disk becomes very small. The photo stays the one taken from Earth: only the size changes.

**Vision réelle**

The scale switches to a **~55° landscape field**, with an optional ground / horizon strip under the sky (`{planet}_horizon`, or a solid tint). The blinding Sun sits about **15° above the horizon**, high enough that even from Mercury the disk stays fully above it. Size is then `width × (angular diameter / FOV)`, so Mercury vs Earth vs the outer planets reads as “Sun in the sky”.

The wheel, or **W** / **S**, **narrows the field** (55° / zoom) and enlarges the Sun in the landscape, up to **thirty-two times**. Zoom is **anchored on the Sun**: its screen position stays the opening one; the horizon drops as you magnify (the Sun no longer leaves the frame). **Drag** or **A** / **D** pans the landscape. Drag still pans vertically. From Earth or Mars: daytime tinted sky and atmospheric haze.

The **Vu depuis** list is the same one as on **Planètes à l'échelle** (available in visible light).

**Magnification**: the same gesture as on the Moon (wheel, **W** / **S**, drag, **A** / **D**), and the same **Grossissement par défaut** button (zoom + pan). Outside Vision réelle, the opening size is the Mercury-fills-frame scale above. The SDO photo is used only outside Vision réelle: zoom makes it larger, it does not invent a sharper one.

**Header**: title, computer time, image source, and the **Nord vers le bas** checkbox (a 180° turn; labels stay upright). The subtitle reminds you: use the wheel or **W** / **S** to zoom, drag or **A** / **D** to pan.

**Under the disk**: name, diameter in **arcminutes** (′), distance in astronomical units; in Vision réelle, visual magnitude as well.

If the network is down, the last saved image is shown again. With no saved image, a plain fallback disk is drawn at the same scale.

### Ephemerides

Tables covering **365 days** from the shared clock, for events **visible from your coordinates**. The header repeats Date / Hour / Minute / **Maintenant**. Recalculation happens on first visit, when the **calendar day** changes, or when the observer site changes. Changing only the hour or minute does not restart the job. While an event popup is open, the tables keep their original start day.

The job runs in the background: other tabs stay usable. A **Calcul en cours** message names the current step. With no coordinates, the tables stay empty.

Underlined dates are clickable: they open an **animation popup** (eclipse, conjunction, planetary occultation, comet, Jovian shadow). The popup has its own **Reculer / − 1 fois / Lecture / + 1 fois / Arrêt** bar, with a step in **seconds**, **minutes**, or **hours**, and the time shown to the second. In the view, **W** / **S** zoom. On a conjunction, an occultation, or Jupiter's moons, **A** / **D** also pan.

| Row | Tables |
|-----|--------|
| 1 | **Éclipses lunaires** (type, magnitude, penumbra) · **Éclipses solaires** (type, % of the Sun, altitude) |
| 2 | **Conjonctions Planète – Planète** · **Occultations (Lune–Planète / Planète–Planète)** · **Comètes proches du périhélie (mag ≤ 5)** |
| 3 | **Conjonctions Lune – Planète** · **Occultations Lune – Étoiles (mag ≤ 4)** · **Ombres de satellites sur Jupiter** |

Both conjunction tables have a **Séparation max** threshold: 1° / 5° / 10° buttons, or a value from 0.5° to 15°. Default: 5°.

A click on a **Moon–star occultation** does not open the popup: it switches to the **Lune** tab, 5 minutes before immersion, with the star labelled.

### Aurora borealis

Night-red background. This tab follows **current time** and the **computer IP location only** (a manual menu site is not used). The **Vision réelle** checkbox is disabled. There is no animation bar.

**Left — Present**

- Aurora percentage overhead and at the **horizon**.
- **Solar wind** gauges (DSCOVR / RTSW): speed (km/s), **Bz** (nT; a negative value is favourable), density (/cm³), Bt (nT).
- **Kp** index: now, and in about 1 hour.
- **Kp forecast** for 1, 2, or 3 days: local time, Kp, kind (observed / estimated / predicted).

**Right — Last 3 days**

Charts of Bz, Bt, Kp, Hp30 (GFZ), plasma speed, density, and temperature. Wheel / drag inside a chart to zoom and pan. With the pointer over a chart, **W** / **S** zoom and **A** / **D** pan that chart.

Data come from **NOAA SWPC** and **GFZ**. They refresh periodically. At the bottom: AURORASPOTTER, AURORASPOTTER GLOBE, NOAA 30 Minutes Forecast, Live Aurora Map.

### Optional images

Place files in **`assets/textures`** next to the program (or your usual working folder). Maps may already be present there.

| File | Body |
|------|------|
| `mercury.png` … `neptune.png` | Planets |
| `earth.png` | Earth (same framing as the other planets) |
| `moon.png` | Moon (equirectangular, north up) |
| `io.png`, `europa.png`, `ganymede.png`, `callisto.png` | Galilean moons (satellite window) |
| `mercury_horizon.png` … `neptune_horizon.png`, `earth_horizon.png` | Ground / horizon strip (Sun Vision réelle) |
| `geo_map_earth.jpg` | Map in the **Emplacement** window |

**PNG** or **JPEG**. Planets: longitude 0° at the **left** edge of the map. Moon: longitude 0° at the **center** (near side centered). Site map: longitude −180° on the left, 0° at the centre, north up.

**Optional Sun horizon**: **ground only**, **top of the image** = horizon line (no sky in the file). Used only with Vision réelle on the Soleil tab; without a file, a tint from the planet albedo fills the band.

**Optional Moon relief**: `moon_bump.png` or `.jpg`, grayscale, **brighter = higher**, same framing as `moon.png`. Without it, the Moon uses smooth lighting only.

After adding or changing a file, **change the time by one minute or click the view** to refresh.

### Known limits

- One instant at a time (no multi-date comparison).
- Comets use the current MPC catalog (two-body Kepler elements; no non-gravitational forces). No asteroids. The planetary moons shown are the brightest of each planet; Neptune shows only Triton.
- Artificial satellites use SGP4 and CelesTrak elements; error grows away from the epoch. This is not tenth-of-a-second tracking for an observing run.
- Their places are amateur-atlas accuracy (about one arcminute), not a spacecraft ephemeris.
- Ephemeris tables are amateur forecasts for a site, not a professional almanac. An IP location is not observatory GPS.
- Planet and Moon textures are static, with no weather. On Jupiter the Great Red Spot follows its System II longitude (IMCCE JGRS service); the rest of the photo does not change. Offline, the last saved longitude is used, or a fallback drift.
- The Sun picture is the latest frame for the chosen filter at download time (often a few minutes behind), not a reconstruction for a past date. From another planet, that photo does not rotate to the solar hemisphere facing that planet.
- Aurora forecasts depend on the current NOAA / GFZ feeds; a network drop keeps the last values, or a waiting screen.
- Lunar bump shading exaggerates slopes; it does not model deep crater shadowing.
- Moon and Sun magnification cannot go below the opening size. Pushed far, it softens the picture: it does not add detail that is not in the lunar map or the SDO photo.
- Suited to amateur use (years −100 to 2500), not professional mission planning.

### Quick workflow

1. Set **Position observateur** if needed (**Modifier…**).
2. Open **Système Solaire** for the 3D map; click a planet for its Earth-based detail.
3. Open **Système Terre-Lune** for Earth, Moon, and artificial satellites.
4. Set **Date** / **Heure** in the bottom bar (or **Maintenant**), or double-click for the calendar.
5. Open **Planètes à l'échelle** to compare sizes and phases.
6. Open **Lune** for the Moon and the star field.
7. Open **Soleil** for the Sun as it is now; pick a **Filtre** if you like.
8. Open **Éphémérides** and click a date to animate the event.
9. Open **Aurores Boréales** for Kp, solar wind, and IP-site forecasts.
10. Toggle **Nord vers le bas** and **Axe du pôle** to match your habit.
11. Check **Vision réelle des objets** for eyepiece-like brightness and sky.
12. In **Animation**, set the step, then press **Lecture**, **Reculer**, **+ 1 fois**, or **− 1 fois**.
13. On **Lune** or **Soleil**, the wheel or **W** / **S** magnifies, and drag or **A** / **D** pans. **Grossissement par défaut** restores the opening size. On **Système Solaire** and **Système Terre-Lune**, **Q** / **E** turn the view in plane, **R** / **F** tilt it up or down.
14. On **Planètes à l'échelle**, choose **Vu depuis**, or double-click a planet for its moons.

---

## Licence

Voir le dépôt pour les conditions de distribution. Les cartes d'images que vous ajoutez localement restent sous **votre** responsabilité (droits d'auteur et sources).

Le fond d'étoiles des vues SIM (satellites, conjonction / occultation, éclipse solaire), de **Système Solaire** et de **Lune** utilise un extrait (magnitude ≤ 8) de la base **HYG** (Hipparcos / Yale / Gliese), © David Nash / Astronomy Nexus, licence [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).

Les éléments des satellites artificiels viennent de **CelesTrak**. Les données d'aurores viennent de **NOAA SWPC** et **GFZ**. Le catalogue de comètes vient du **Minor Planet Center**.

*Creations-Daniel-Dube*
