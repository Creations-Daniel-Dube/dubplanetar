# dubPlanetar — Mini simulateurs Système Solaire

**Version 3.7.14**

Manuel illustré : [https://creations-daniel-dube.github.io/dubplanetar/documentation/](https://creations-daniel-dube.github.io/dubplanetar/documentation/). La copie du dépôt reste [`documentation/index.html`](documentation/index.html).

Application de bureau pour visualiser les planètes, la Lune et le Soleil telles qu'elles apparaîtraient dans un télescope, avec les vraies tailles angulaires. Les planètes et la Lune montrent aussi leur phase, à l'instant choisi. Le Soleil suit l'heure de l'ordinateur.

On peut en outre :

- parcourir le **Système Solaire** en vue 3D (orbites, zoom, rotation, pan), voir les **comètes** proches du périhélie, et ouvrir le détail d'une planète ou d'une comète d'un clic ;
- regarder le **Suivi Satellites (Terre)** en 3D, avec les satellites artificiels (SGP4) à leur place géocentrique ;
- regarder les planètes et le Soleil **depuis une autre planète** que la Terre (la Lune reste vue de la Terre) ;
- ouvrir, par un double-clic, la vue **planète et satellites** de Mercure à Neptune depuis la Terre, ou la Terre et la Lune depuis une autre planète ;
- lire au **survol** d'un objet du ciel une bulle d'infos (nom, magnitude, couleur, et les grandeurs du type d'objet) ;
- consulter les **Éphémérides** (365 jours, visibles depuis vos coordonnées) : éclipses, conjonctions, occultations, comètes brillantes, ombres sur Jupiter ;
- enregistrer une **photo PNG** ou une **vidéo MP4** HD d'un événement d'éphémérides, ciel et sol, sans l'interface ;
- suivre les **aurores boréales** (Kp, vent solaire, prévisions NOAA / GFZ) pour la position IP de l'ordinateur ;
- régler la **position de l'observateur** (géolocalisation IP, carte, ou coordonnées saisies) ;
- **grossir** la Lune et le Soleil à la molette (et les déplacer en glissant), puis revenir à la taille d'ouverture avec **Grossissement par défaut** ;
- choisir un **filtre solaire** (lumière visible, Hydrogène Alpha, Corona Hole, Magnétosphère) sur l'onglet Soleil ;
- regarder une planète ou la Lune dans une **vue télescope**, avec ouverture, focale, oculaire et Barlow, à la taille donnée par le grossissement.

Le dépôt GitHub : [Creations-Daniel-Dube/dubplanetar](https://github.com/Creations-Daniel-Dube/dubplanetar)

---

## Manuel de l'utilisateur (français)

La version illustrée, avec captures d'écran, est en ligne : [https://creations-daniel-dube.github.io/dubplanetar/documentation/](https://creations-daniel-dube.github.io/dubplanetar/documentation/). Dans le logiciel, le **?** rouge du menu ouvre cette page. Le texte ci-dessous reste la référence complète.

### Démarrage

Lancez le programme **dubPlanetar**. Une fenêtre s'ouvre : menu à gauche, ciel et vue à droite. Au premier démarrage, la vue **Système Solaire** est affichée avec la date et l'heure actuelles (arrondies à la minute).

La **position observateur** apparaît en bas du menu. Au lancement, le logiciel tente une géolocalisation IP (cache `%LOCALAPPDATA%/dubPlanetar/`, valable 7 jours). Elle sert aux tables d'**Éphémérides**, au fond d'étoiles topocentrique de la **Lune**, et à d'autres calculs liés au site. Les **Aurores Boréales** utilisent toujours la position IP de l'ordinateur, même si vous avez saisi des coordonnées à la main.

### Menu (colonne de gauche)

Les entrées du menu mènent aux parties du logiciel. **Vues Télescopes** est indenté sous **Soleil**.

| Bouton | Rôle |
|--------|------|
| **Système Solaire** | Carte 3D du Système solaire (Soleil, planètes, Lune et comètes). |
| **Suivi Satellites (Terre)** | Terre, Lune et satellites artificiels, vue géocentrique 3D. |
| **Planètes à l'échelle** | Mercure à Neptune sur une même échelle en secondes d'arc. |
| **Lune** | La Lune en grand sur tout l'écran, avec le fond d'étoiles et les planètes proches. |
| **Soleil** | Le Soleil maintenant, à l'heure de l'ordinateur. |
| **Vues Télescopes** | Vue à l'oculaire d'une planète ou de la Lune, selon le télescope choisi. |
| **Éphémérides** | Tables de 365 jours, visibles depuis vos coordonnées. |
| **Aurores Boréales** | Conditions et prévisions d'aurores pour le site IP. |

Sous ces boutons, le **?** rouge ouvre le [manuel illustré](https://creations-daniel-dube.github.io/dubplanetar/documentation/) dans le navigateur. Il faut une connexion Internet.

La **date**, l'**heure** et l'**animation** se règlent dans le bandeau en bas des écrans **Système Solaire**, **Suivi Satellites (Terre)**, **Planètes à l'échelle**, **Lune** et **Vues Télescopes** (pas d'onglet dédié). L'onglet **Éphémérides** reprend la même horloge pour sa fenêtre de 365 jours.

En bas du menu, **Position observateur** affiche la ville (ou « Position manuelle ») et les coordonnées. **Modifier…** ouvre la fenêtre **Emplacement**.

### Position observateur

**Modifier…** ouvre **Emplacement** :

- Carte Terre (`geo_map_earth.jpg`, longitude −180° à gauche, 0° au centre). **Molette** ou **W** / **S** : zoom (jusqu'à ×16). **Glisser** ou **A** / **D** : déplacer. **Clic** : poser le point rouge. Les touches restent enfoncées pour un mouvement continu. Pendant une saisie (latitude, longitude), les lettres restent dans le champ.
- Boutons **−**, **+**, **Vue entière**.
- Champs **Latitude** (−90°…+90°) et **Longitude** (−180°…+180°), 4 décimales.
- **Appliquer** enregistre la position manuelle (cache local). **Géolocalisation IP** relance une recherche réseau. La croix ou **Échap** ferment la fenêtre.

Les disques restent éclairés pour montrer le détail : phase, cartes, relief. Les planètes sont nettement plus claires, et la Lune encore davantage.

### Date, heure et animation

Le bandeau bas est l'**horloge commune** des vues **Système Solaire**, **Suivi Satellites (Terre)**, **Planètes à l'échelle**, **Lune** et **Vues Télescopes**. Tout ce que vous réglez ici s'applique en même temps à ces vues, et sert aussi de point de départ aux tables de l'onglet **Éphémérides** (fenêtre de 365 jours). L'onglet **Soleil** ne la suit pas : il reste à la date et à l'heure actuelles de l'ordinateur. **Aurores Boréales** n'utilise pas cette horloge.

**À droite — Date**

- Titre **Date**, puis **Heure** (0–23) et **Minute** (0–59).
- **Maintenant** : revient à la date et à l'heure locales du moment (minute tronquée).
- La ligne verte rappelle l'instant en **heure locale** et l'équivalent **UTC**.
- **Double-cliquez** cette ligne pour ouvrir un calendrier (mois français, grille lu…di) et changer le jour, le mois ou l'année (**−100** à **2500**). Un champ **AAAA-MM-JJ** permet une saisie directe (zéros optionnels, année négative possible) ; **OK** ou **Entrée** valident. Les jours invalides sont ajustés automatiquement.

**À gauche — Animation**

- **Reculer** recule, **− 1 fois** recule d'un seul saut, **Lecture** avance, **+ 1 fois** avance d'un seul saut, **Arrêt** fige l'instant dès le premier clic. Le sens en cours est en vert. Le premier pas part tout de suite, puis un pas toutes les 0,7 s, une fois l'image affichée.
- Pendant la préparation, **Génération en cours...** s'affiche au centre. L'image précédente reste visible, et Arrêt, le menu et la date restent utilisables.
- **Saut** : un nombre et une unité. Minutes de 1 à 60, heures de 1 à 24, jours de 1 à 365, mois de 1 à 12, années de 1 à 10. Sur **Suivi Satellites (Terre)**, l'unité **Secondes** (1 à 60) est aussi proposée, pour suivre les satellites. Le saut d'ouverture est de **1 jour**.
- L'heure et la minute ne changent pas pendant un saut en jours, mois ou années. Un 31 ramené dans un mois plus court tombe sur le dernier jour de ce mois.
- La lecture s'arrête à l'an **−100** et à l'an **2500**.
- Les onglets **Soleil**, **Éphémérides** et **Aurores Boréales** n'ont pas ce bandeau. Changer d'onglet n'arrête pas la lecture.

### Système Solaire

Vue **3D** du Système solaire à l'instant choisi, dessinée par le moteur graphique GPU. Le Soleil est une source de lumière au centre. De très loin, il se lit comme une étoile très brillante, de l'ordre de la magnitude −5 : noyau serré, halo court et quatre branches de diffraction, plus lumineuse que Vénus. Ce n'est plus un disque blanc. Dès que les orbites de la Terre et de Mars sont lisibles, le halo reste à l'intérieur. En zoomant, l'étoile se fond progressivement dans le disque solaire : les branches s'effacent et le noyau grandit sur plusieurs crans de molette. Le curseur **Luminosité Soleil** part de 8. Une planète qui passe devant le cache. Les planètes texturées, les anneaux, la Lune et les comètes sont éclairés par cette lumière. La Lune est dessinée près de la Terre : son diamètre suit l'échelle de la Terre affichée, et son centre est à **2 rayons terrestres affichés** du centre de la Terre, dans la direction réelle. Son orbite, gris clair comme celles des planètes, suit la case **Orbites des planètes**. Les comètes assez brillantes (magnitude ≤ 5) ont un noyau et des queues ; les plus faibles sont de petits points visibles, d'autant plus petits que la magnitude est faible. Étiquettes en français, fond d'étoiles du catalogue HYG (magnitude ≤ 8) sur la sphère céleste, avec le même halo coloré que les autres écrans. Les étoiles faibles restent discrètes. Zoomer la carte ne change ni la taille ni la luminosité de ce fond.

**Comètes**

Au démarrage, un fil d'arrière-plan charge le catalogue MPC **AllCometEls.txt** (cache `%LOCALAPPDATA%/dubPlanetar/`, rafraîchi s'il a plus de 7 jours). Sur **Système Solaire**, seules les comètes avec périhélie dans la fenêtre **[−3 mois, +12 mois]** autour de la date affichée (ou encore proches du Soleil, `r ≤ 8 UA`), hors fragments **SOHO**, sont dessinées, filtrées aussi par le curseur de magnitude et la case **Comète périodique** (décochée par défaut : les périodiques restent masquées). Un bandeau jaune **Traitement des comètes en cours...** apparaît tant que le catalogue n'est pas prêt. **Clic** sur une comète : fenêtre de détail (éléments orbitaux, distance, rendu agrandi).

En haut au centre : **recherche de comète** (catalogue hors SOHO, périhélie entre les années **−100** et **2500** — plage du calendrier). Tapez un nom ou une désignation, triez par **Nom** ou par **Périhélie** (récent → ancien), puis choisissez une entrée dans la liste : la date et l'heure du bandeau passent au jour du périhélie (l'animation s'arrête) et la vue se centre sur la comète (fenêtre de détail). La comète choisie reste dessinée même hors du filtre carte habituel ; les cases d'affichage et le curseur de magnitude sont ajustés pour qu'elle soit visible.

**Commandes**

- **Molette** ou **W** / **S** : zoom. **W** s'approche, **S** s'éloigne.
- **Bouton droit** + glisser : rotation (yaw / pitch). **Q** : rotation antihoraire. **E** : rotation horaire. **R** : rotation vers le haut. **F** : rotation vers le bas.
- **Bouton gauche** + glisser : pan. **A** / **D** : vers la gauche / vers la droite.
- Les touches restent enfoncées pour un mouvement continu. Le déplacement **A** / **D** et les rotations **Q** / **E** / **R** / **F** ralentissent quand le zoom rapproche un objet. Pendant la recherche de comète, les lettres restent dans le champ.
- **Clic** (sans glisser) sur une planète, ou sur la Lune : ouvre une fenêtre **« {planète} vue depuis la Terre »** (phase, carte, anneaux le cas échéant, cases Nord / Axe du pôle). Si le pointeur est sur le disque terrestre, la Terre garde la priorité sur la Lune. Échap ferme la fenêtre.
- **Clic** sur une comète : ouvre sa fenêtre de détail.
- **Survol** d'une planète, de la Terre, de la Lune, du Soleil, d'une comète ou d'une étoile HYG (magnitude ≤ 8) : bulle d'infos. Un objet au premier plan l'emporte sur une étoile derrière lui. Pendant un glisser, la bulle disparaît. Le clic reste inchangé.
- Case **Afficher les comètes** (cochée par défaut).
- Case **Orbites des planètes** (cochée par défaut). Les orbites des planètes et celle de la Lune sont gris clair. Décochée, elles disparaissent ; les planètes et la Lune restent visibles.
- Case **Étiquettes planètes** (cochée par défaut) : noms du Soleil, des planètes et de la Lune. Décochée, ces noms disparaissent ; les objets restent visibles.
- Case **Orbites des comètes** (cochée par défaut). Les orbites des comètes sont bleu acier foncé. Décochée, elles disparaissent ; les comètes restent visibles. La case est inactive quand **Afficher les comètes** est décochée.
- Case **Étiquettes comètes** (cochée par défaut) : nom d'une comète si sa magnitude estimée est inférieure ou égale à 7. Décochée, ces noms disparaissent ; les comètes restent visibles. La case est inactive quand **Afficher les comètes** est décochée.
- Curseur **Magnitude ≤** (défaut 12 ; les comètes plus faibles que le seuil sont masquées).
- Curseur **Luminosité Soleil** (défaut 8 ; intensité du halo, et de près sa taille).
- Case **Comète périodique** (décochée par défaut), sur la ligne suivante, sous **Afficher les comètes**.
- **Grossissement par défaut** : revient au cadrage, pan et orientation d'ouverture (vue polaire écliptique).
- Barre d'échelle en UA.

Cette vue suit la date et l'animation du bandeau.

### Suivi Satellites (Terre)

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
- **Clic** sur un point : sélection. L'orbite de l'objet sélectionné s'affiche en cyan.
- **Survol** d'un satellite, de la Terre ou de la Lune : bulle d'infos (pour un satellite : type, NORAD, altitude, inclinaison, époque et âge). Le nom de l'objet survolé reste affiché. Pendant un glisser, la bulle disparaît.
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

- Phase solaire : le côté jour est éclairé par le Soleil, le limbe s'assombrit un peu, le terminateur est adouci. Le côté nuit reste sombre et cache les étoiles derrière le disque. Sur la Terre vue depuis une autre planète, la Lune y laisse une lumière cendrée faible. Les cornes de Vénus s'allongent un peu en croissant.
- Les étoiles ont partout le même portrait : un disque coloré, sans cœur blanc séparé ni branches. Le rayon et la luminance viennent de la magnitude et du champ de vue, d'après `computeRCMag` de Stellarium, avec une adaptation d'œil de nuit fixe. Un champ plus étroit agrandit les étoiles. À grossissement 1, vers 55°, les magnitudes faibles s'effacent : une étoile de magnitude 6 est déjà discrète, et au-delà de 7 environ l'étoile n'est plus dessinée. Zoomer, ou grossir au télescope, révèle ensuite les étoiles plus faibles, jusqu'au catalogue et à la limite de l'ouverture. Sur **Système Solaire**, le fond d'étoiles reste celui du grossissement 1 : le zoom de la carte ne le change pas. Au télescope, l'ouverture change l'éclat de l'étoile, halo et centre, sans agrandir le halo. Un 400 mm montre une étoile nettement plus claire qu'un 50 mm. Le halo reprend le disque doux de Stellarium : une étoile brillante occupe visiblement plus de place qu'une étoile faible. La couleur B−V teinte le halo (HYG et étoiles faibles) : bleu-blanc pour les chaudes, orange pour les froides ; pastille d'info = même teinte ; sans B−V, teinte pâle. Il n'y a ni extinction atmosphérique ni pollution lumineuse. Le halo est généré en mémoire. Hors télescope, la vue est à l'œil nu. Un disque de planète sous 7 points se dessine comme une étoile de sa magnitude ; dès 7 points, seul le disque reste.
- **Survol** d'un objet du ciel : bulle sombre à bord vert, reconstruite à chaque instant. Elle disparaît dès que le pointeur quitte l'objet, et pendant un glisser. Un objet au premier plan l'emporte sur une étoile derrière lui. Les clics restent inchangés (détail, sélection, double-clic, suivi). Selon le type : **étoile** — **nom** (nom propre IAU si connu, sinon Bayer/Flamsteed, sinon HIP ou Gaia), **magnitude** et **couleur** (pastille + B−V) ; **planète / Terre** — nom, magnitude, pastille, distance en UA, diamètre apparent, % éclairé, angle de phase, latitude sous l'observateur, axe du pôle, limbe éclairé ; sur **Planètes à l'échelle**, rappel **Double-clic : satellites** quand c'est possible ; **Lune** — nom, magnitude, pastille, distance en km, diamètre en ′, % éclairé, phase (nom et angle), latitude sub-terrestre ; **Soleil** — nom, magnitude −26,7, pastille, distance en UA, diamètre en ′, disque entier, et le filtre SDO sur l'onglet **Soleil** ; **comète** — nom / désignation, magnitude estimée, r, Δ, H, n ; **satellite naturel** — nom, planète, magnitude, pastille, diamètre apparent, % éclairé si pertinent ; **satellite artificiel** — nom, type, NORAD, altitude, inclinaison, époque et âge. Sur les vues topocentriques (fenêtre de capture, **Lune** si le site est connu) : azimut et hauteur en plus. Même geste sur **Planètes à l'échelle**, **Lune**, **Soleil**, **Vues Télescopes**, le détail d'une planète, les satellites, le détail d'une comète, les popups d'éphémérides, **Système Solaire** (y compris les étoiles HYG, magnitude ≤ 8) et **Suivi Satellites**.
- Les facteurs d'affichage sont regroupés dans [`src/parametres_visuels.rs`](src/parametres_visuels.rs), sous le titre **Paramètres visuelles du logiciel**. Les échelles d'étoiles valent **1.0**, comme les défauts Stellarium : l'échelle absolue grossit toutes les étoiles, l'échelle relative accentue les plus brillantes. Les facteurs de luminosité des planètes, des satellites et de la Lune valent **1.0** pour conserver l'affichage actuel ; **2.0** double la grandeur. La carte **Système Solaire** reprend le même portrait d'étoile, figé au grossissement 1. Seules les étoiles assez brillantes restent nettes, et le zoom de la carte ne les change pas. La luminosité de la Lune sur l'écran **Lune** n'utilise pas le facteur de Lune des autres écrans. Après modification, recompiler le logiciel.
- Trait bleu : **axe du pôle nord** de la planète (si la case est cochée).
- **Saturne** et les autres mondes à anneaux : anneaux inclus lorsque l'inclinaison le permet ; ombre portée simplifiée sur les anneaux à certains angles.
- Sans photo personnelle : couleur unie typique de la planète.
- Avec photo (voir « Images optionnelles ») : carte en projection équatoriale, nord en haut sur la carte.

**Cases à cocher**

- **Nord vers le bas** — décochée (par défaut) : le Nord est vers le haut (convention carte / photographie). Cochée : comme dans un télescope astronomique inversé, le Nord est vers le bas ; les textes restent lisibles.
- **Axe du pôle** — décochée par défaut. Cochée : dessine le trait bleu de l'axe.
- **Étoiles faibles** — cochée par défaut. Ajoute les étoiles de magnitude supérieure à 8 et jusqu'à 12 (catalogue embarqué dérivé de Gaia / Hipparcos). Décochée : seulement le catalogue HYG (magnitude ≤ 8). La même case vaut pour **Lune**, le détail d'une planète, les satellites et les conjonctions / occultations.

**Liste — Vu depuis**

- Par défaut : **la Terre**. Mercure à Neptune gardent leurs places.
- Une autre planète : la vue est celle qu'on aurait depuis cette planète. Elle quitte l'écran et **la Terre** occupe sa case, avec le diamètre, la phase et l'orientation recalculés.
- Le même choix vaut pour l'onglet **Soleil**. La Lune, elle, reste vue de la Terre.

**Survol de la souris**

Passez la souris sur un disque, un point de planète ou une étoile du champ : la bulle d'infos du geste commun s'affiche. Pour une planète, elle donne nom, magnitude, pastille, distance, diamètre, % éclairé, angle de phase, latitude sous l'observateur, axe du pôle et limbe éclairé. Quand la fenêtre satellites est disponible, la bulle rappelle aussi **Double-clic : satellites**.

**Double-clic — satellites**

Quand **Vu depuis** est la Terre, un double-clic sur Mercure, Vénus, Mars, Jupiter, Saturne, Uranus ou Neptune ouvre une fenêtre. Mercure et Vénus n'ont pas de satellites : la fenêtre montre la planète seule dans son champ d'étoiles.

Quand **Vu depuis** est une autre planète, seul un double-clic sur **la Terre** ouvre la fenêtre. Elle montre la Terre et la Lune telles qu'on les voit depuis cette planète : écart, diamètres, phases et orientations.

La planète est dessinée comme dans la grille (phase, carte, anneaux, axe si demandé). Son éclat suit sa magnitude, comme dans **Vues Télescopes** : Jupiter, vers la magnitude −2,4, est le disque le plus clair, avec son halo. Les satellites, les étoiles, les comètes et les autres planètes encore trop petits pour un disque ont le même portrait qu'à l'oculaire : halo coloré, cœur, rayon et luminance selon la magnitude. Le champ réel de la fenêtre fixe le grossissement de ce portrait, sans reprendre le champ étroit qui gonflait les points. Jupiter reste plus clair que ses lunes. Le fond du champ montre les **étoiles** HYG jusqu'à la magnitude 8, plus les étoiles faibles jusqu'à la magnitude 12 si **Étoiles faibles** est cochée, projetées dans le même plan céleste. Les étoiles du catalogue et les lunes faibles, dont Titan, restent visibles sans zoomer. Zoomer agrandit les disques et les écarts, et resserre le champ : les étoiles et les lunes encore ponctuelles grandissent alors comme au télescope. Le **survol** d'une étoile, de la planète, d'un satellite ou d'une comète ouvre la bulle d'infos. Le disque de la planète cache les étoiles, y compris sur le côté non éclairé. Les autres planètes, la Terre et la Lune apparaissent lorsqu'elles sont dans le champ, derrière le disque si elles sont plus lointaines, devant si elles sont plus proches. Les comètes du catalogue courant, hors fragments SOHO, s'affichent de la même façon, jusqu'à la magnitude 8 ou 12 selon **Étoiles faibles** ; le nom s'écrit si la magnitude est au plus 7. Autour, les satellites les plus lumineux sont à leur place réelle :

| Planète | Satellites |
|---------|------------|
| Terre | Lune (seulement vue depuis une autre planète) |
| Mars | Phobos, Déimos |
| Jupiter | Io, Europe, Ganymède, Callisto |
| Saturne | Téthys, Dioné, Rhéa, Titan, Japet |
| Uranus | Miranda, Ariel, Umbriel, Titania, Obéron |
| Neptune | Triton (les autres sont trop faibles) |

Le champ de départ contient l'orbite la plus large : les lunes sont alors des étoiles, classées par magnitude. Sans satellite, le champ d'ouverture vaut quatre diamètres de la planète. La molette, ou **W** / **S**, zoome sans changer les écarts ni les diamètres. **A** / **D** déplacent la vue. Dès qu'un satellite atteint 7 points, il devient un disque avec sa phase, sans le halo d'étoile. Une lune derrière la planète, ou dans son ombre, disparaît. Sur Jupiter et Saturne, l'ombre de la lune est dessinée sur le disque quand elle tombe du côté visible. Au-delà de la magnitude 16, le point n'est plus tracé. Si **Noms des satellites** est cochée, le nom s'affiche sous le satellite, centré sur lui.

La fenêtre suit la date et l'animation. Elle reprend les cases **Nord vers le bas**, **Axe du pôle**, **Étoiles faibles** et **Noms des satellites**. La croix ou Échap ferment la fenêtre. Changer **Vu depuis** la ferme aussi.

### Lune

Même date et heure que les planètes, mais **un seul disque**, aussi grand que le cadre le permet. Une Lune de **35′** le remplit ; plus elle est loin, plus le disque rétrécit (super-Lune près du périgée, plus petite à l'apogée). Le fond montre les **étoiles** HYG (magnitude ≤ 8) et, si **Étoiles faibles** est cochée, les étoiles faibles jusqu'à la magnitude 12, alignées sur la Lune vue du site observateur (topocentrique dès que les coordonnées sont connues). Leur portrait est le même partout : halo coloré B−V, rayon et luminance selon la magnitude et le grossissement. À l'ouverture, les étoiles faibles s'effacent ; zoomer les fait apparaître. Le **survol** du disque, d'une planète proche ou d'une étoile ouvre la bulle d'infos. Le disque cache les étoiles derrière lui, y compris le côté non éclairé. Mercure à Neptune apparaissent lorsqu'elles sont dans le champ, à leur place topocentrique dès que le site est connu. Une planète plus lointaine que la Lune passe derrière le disque ; une planète plus proche passe devant. Sous 7 points, la planète est une étoile de sa magnitude ; à partir de 7 points, c'est un disque avec sa phase.

**En-tête** : titre, date, cases **Nord vers le bas**, **Axe du pôle** et **Étoiles faibles**. Pendant la molette, un cercle vert suit le zoom ; l'image détaillée n'est recalculée qu'à l'arrêt.

**Sous le disque** : nom, diamètre en **minutes d'arc** (′), pourcentage éclairé. Le côté non éclairé par le Soleil reste visible en lumière cendrée, plus nette près de la nouvelle Lune, quand la Terre éclaire cette face. Le disque est nettement plus clair.

**Grossissement** : la molette, le pavé tactile (pointeur sur l'image) ou **W** / **S** agrandit le disque jusqu'à **huit fois** la taille d'ouverture. On ne peut pas le rendre plus petit que cette taille (une Lune de 35′ qui remplit le cadre, ou plus petite si elle est loin). **Glisser** ou **A** / **D** déplace l'image dans le cadre. Le glisser garde aussi le déplacement vertical. Le cercle vert suit aussi le zoom clavier ; l'image détaillée n'est recalculée qu'à l'arrêt. Le bouton **Grossissement par défaut**, à droite, revient à cette taille et recentre ; il est inactif quand on y est déjà. Le grossissement reste si vous changez d'onglet.

**Relief (optionnel)** : si une carte de hauteur `moon_bump` est présente (voir ci-dessous), les crêtes et pentes sont un peu plus claires ou plus sombres selon l'angle du Soleil — surtout près du **terminateur**. Le côté non éclairé ne montre pas ces cratères comme s'ils recevaient le Soleil. Ce n'est pas une simulation d'ombres portées au fond des cratères.

**Survol** : nom, magnitude, pastille, distance en kilomètres, diamètre en minutes d'arc, % éclairé, phase (nom et angle), latitude sub-terrestre. Si le site est connu, azimut et hauteur en plus.

Depuis **Éphémérides**, un clic sur une occultation **Lune – étoile** ouvre cet onglet **5 minutes avant** l'immersion, avec le nom de l'étoile (nom propre ou HIP) et le saut d'animation en **secondes** (30 s).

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

Avec un filtre autre que **Lumière visible**, **Vu depuis** est désactivé : la vue est forcée depuis la Terre.

À chaque lancement (ou changement de filtre), le logiciel télécharge l'image correspondante et n'en garde que le disque utile. Le Soleil n'a pas de phase : le cercle est toujours entier. Sa taille à l'écran suit la **vraie distance entre l'observateur et le Soleil**, avec le Soleil vu de **Mercure** comme référence : ce disque remplit le cadre, et les autres planètes sont plus petites dans le même rapport. Le texte sous le disque garde le diamètre réel en minutes d'arc. Depuis la Terre, il est un peu plus grand début janvier, au périhélie, qu'au début juillet, à l'aphélie (environ 3 %). Depuis Neptune le disque devient très petit. La photo reste celle vue de la Terre : seule la taille change.

**Grossissement** : même geste que pour la Lune (molette, **W** / **S**, glisser, **A** / **D**), et le même bouton **Grossissement par défaut** (zoom + pan). La taille d'ouverture est celle du paragraphe Mercure. Le zoom agrandit la photo SDO, il n'en fabrique pas une plus fine.

**En-tête** : titre, heure de l'ordinateur, origine de l'image, case **Nord vers le bas** (rotation de 180°, les textes restent lisibles). Le sous-titre rappelle : molette ou **W** / **S** pour zoomer, glisser ou **A** / **D** pour déplacer.

**Sous le disque** : nom, diamètre en **minutes d'arc** (′), distance en unités astronomiques.

**Survol** du disque : bulle d'infos (nom, magnitude −26,7, pastille, distance en UA, diamètre en ′, disque entier, filtre choisi).

Si le réseau manque, la dernière image enregistrée est réaffichée. Sans aucune image en réserve, un disque uni de secours prend la place, à la même échelle.

### Vues Télescopes

Sous **Soleil**, **Vues Télescopes** montre une planète ou la Lune comme dans l'oculaire, vue depuis la Terre. L'écran suit l'horloge commune : à l'ouverture, la date est celle du logiciel, puis le bandeau du bas continue de s'appliquer.

**En-tête** : titre, date locale, puis six listes.

| Liste | Valeurs | Défaut |
|-------|---------|--------|
| **Ouverture** | 30, 50, 70, 75, 80, 90, 100, 115, 127, 150, 200, 254, 305, 400 mm | 254 mm |
| **Focale** | 14, 20, 28, 35, 50, 70, 100, 200, 300, 400, 500, 650, 750, 900, 1000, 1200, 1250, 1500, 1800, 2032, 2350, 2800, 3910 mm | 1250 mm |
| **Oculaire** | 4, 6, 8, 10, 12, 15, 20, 25, 32, 40 mm | 15 mm |
| **Champ** | 40, 50, 52, 60, 68, 70, 82, 100° | 52° |
| **Option** | Aucun, Barlow 2x, Barlow 3x, Barlow 5x | Aucun |
| **Objet** | Mercure, Vénus, Mars, Jupiter, Saturne, Uranus, Neptune, Lune | Lune |

Ouverture et focale se choisissent séparément. Les cases **Nord vers le bas** et **Étoiles faibles** restent disponibles. L'image d'une planète reçoit un facteur fixe de ×1,20. Chaque étoile a le même disque coloré que sur les autres écrans, sans branches. Le diamètre du halo suit la magnitude et le grossissement. L'ouverture change l'éclat du halo et du centre : un 400 mm montre une étoile nettement plus claire qu'un 50 mm, sans halo plus large pour autant. À faible grossissement, les étoiles de magnitude faible restent discrètes ou disparaissent. Un grossissement plus fort les fait apparaître, sans dépasser la limite de l'ouverture ni le catalogue. Une magnitude plus brillante garde un halo plus large. La couleur vient de l'indice B−V du catalogue (HYG et faibles) : bleu-blanc pour les chaudes, orange pour les froides ; pastille d'info = même teinte ; sans B−V, teinte pâle. Le **survol** de la cible, d'une lune, d'un invité ou d'une étoile ouvre la bulle d'infos. Il n'y a pas de case **Axe du pôle** : cette vue ne dessine pas le trait bleu.

**Au centre**, un cercle est la fenêtre de vision. Son contour est opaque, rouge très foncé. Un champ de **100°** occupe toute la largeur utile. Les autres champs sont proportionnels : **50°** fait un cercle deux fois plus petit. Le diamètre du cercle représente le champ réel. Si le cercle est plus haut que la zone rectangulaire, le haut et le bas sont coupés. **W** / **S** / **A** / **D** le déplacent à l'écran pour voir le reste. S'il tient dans la zone, il peut encore se déplacer tant qu'il reste visible. L'objet est dessiné comme sur **Planètes à l'échelle** ou **Lune** (phase, carte, lumière cendrée et relief lunaire s'il y a une carte). Sa taille suit le grossissement : à même oculaire, passer de 50° à 100° élargit le champ sans changer la taille de l'objet. Les anneaux de Saturne suivent la lumière du Soleil, comme la surface : la face éclairée est claire, la face opposée et l'ombre de la planète restent sombres. Les anneaux n'ont pas de halo. Les anneaux d'Uranus et de Neptune ne sont pas dessinés. À fort grossissement le disque peut déborder et se trouver coupé par le cercle ; à faible grossissement il est plus petit au centre. Tant que ce disque est trop petit pour être vu, la planète se dessine comme une étoile de sa magnitude, avec la couleur de la planète. Vénus, vers la magnitude −4,5, se voit alors comme une étoile très brillante et domine le champ, même avec un oculaire de 40 mm. Dès que le disque atteint 7 points, l'image passe au disque, avec sa phase. Le halo de l'étoile disparaît alors : on ne voit plus le mélange des deux. Cela vaut pour Mercure, Vénus, Mars et les autres planètes. L'éclat du disque d'une planète suit d'abord la **magnitude** de l'objet, puis la **pupille de sortie** (ouverture / grossissement). À même grossissement, un 400 mm montre Vénus ou Jupiter nettement plus clairs qu'un 50 mm. Le disque d'une planète est plus lumineux qu'en vue normale, surtout à grande ouverture. Sa surface éclairée garde le même éclat du centre jusqu'au limbe. Le facteur ×1,20 s'applique à tout le disque. La phase conserve le terminateur. Jupiter, vers la magnitude −2, reste bien plus lumineux que ses satellites, vers la magnitude 5. La Lune s'affiche comme sur l'écran **Lune** : même phase, même carte, même lumière cendrée et même relief s'il y a une carte. Son éclat suit la pupille de sortie : à même grossissement, un 400 mm montre une Lune plus claire qu'un 50 mm. Dès que la pupille atteint 7 mm, l'éclat plafonne. Elle n'a pas de halo. Le halo des planètes est le dégradé de leur zone éclairée : une copie de l'image est floutée, puis posée en Lighten autour du disque. Un croissant garde la forme du croissant, et le halo se voit des deux côtés, sur le limbe et le long du terminateur. Un disque plein a un halo rond. Les objets plus lumineux ont un halo plus fort. Uranus et Neptune n'en montrent pas. Un fort grossissement assombrit le disque, sans rendre Jupiter plus terne que ses lunes. La pupille de sortie ne rend pas le disque plus clair qu'à l'œil nu : au-delà de 7 mm, l'éclat plafonne. Mars, Jupiter, Saturne, Uranus et Neptune montrent aussi leurs satellites, à leur place, sans leur nom. Un satellite plus faible que la limite de magnitude du télescope n'est pas dessiné, et son ombre non plus. Tant qu'il reste un point, son éclat suit sa magnitude et l'ouverture, comme celui d'une étoile. Dès qu'il devient un disque, son éclat suit la pupille de sortie : à même grossissement, un 400 mm le montre plus clair qu'un 50 mm. Les lunes de Jupiter, déjà lumineuses dans des jumelles 12×60, restent des points francs dans un 200 mm ou un 400 mm. Changer d'objet recentre le pointage. Le champ montre aussi les autres planètes et la Lune lorsqu'elles y entrent, avec leurs satellites, à la même échelle. Pendant une conjonction, viser Mars laisse donc voir Jupiter s'il est dans le cercle.

Le fond montre les étoiles à la même échelle. Le disque les cache, côté jour comme côté nuit. Leur aspect suit la magnitude et le grossissement : une étoile plus brillante a un halo plus large, et un faible grossissement efface les étoiles faibles. L'ouverture décide quelles étoiles faibles apparaissent, et elle change l'éclat des étoiles déjà visibles : un 50 mm les montre plus faibles qu'un 400 mm, sans changer leur diamètre. Une étoile plus faible que la magnitude limite du télescope n'est pas dessinée. Cette limite vaut `6,5 + 5 log10(ouverture / 7 mm)` : environ 10,8 pour 50 mm, environ 14,3 pour 254 mm. Le catalogue s'arrête à la magnitude 8, ou 12 si **Étoiles faibles** est cochée. Au-delà, le logiciel ne peut pas montrer d'étoiles même si le télescope les atteindrait.

**W** / **S** / **A** / **D** déplacent le cercle du champ de vue à l'écran : W vers le haut, S vers le bas, A vers la gauche, D vers la droite. Le cercle reste dans la zone. Le glisser bouton gauche ne touche pas au cercle : il déplace seulement la vue à l'intérieur du cercle, dans le sens du geste. Le cercle se déplace plus vite à faible grossissement. À fort grossissement, il ralentit moins vite, et le glisser reste assez ample pour parcourir le disque. Ces touches ne changent pas le grossissement : celui-ci vient seulement des listes.

**Sous le cercle**, recalculé à chaque changement de liste :

- rapport **f/D** (focale / ouverture) ;
- **résolution** de Dawes, `116 / ouverture`, en secondes d'arc ;
- **lumière** captée par rapport à un œil nu de pupille 7 mm, `(ouverture / 7)²` ;
- **grossissement** `(focale / oculaire) × Barlow` ;
- **pupille de sortie** `ouverture / grossissement`, en millimètres ;
- **champ réel** `champ de l'oculaire / grossissement`, en degrés et en minutes d'arc ;
- **limite de magnitude** du télescope ;
- nom de l'objet, diamètre apparent, pourcentage éclairé, magnitude.

Avec les réglages d'ouverture (254 mm, 1250 mm, oculaire 15 mm, champ 52°, sans Barlow), le grossissement est d'environ 83× et le champ réel d'environ 37′. Une Lune d'environ 30′ remplit alors presque le cercle. Le cercle de 52° occupe 52 % de la largeur utile.

### Éphémérides

Tables sur **365 jours** à partir de l'horloge commune, pour les événements **visibles depuis vos coordonnées**. L'en-tête reprend Date / Heure / Minute / **Maintenant**. Recalcul au premier accès, si le **jour** change, ou si la position observateur change. Changer seulement l'heure ou la minute ne relance pas le calcul. Pendant une popup d'événement, le jour d'origine des tables reste figé.

Le calcul tourne en arrière-plan : les autres onglets restent utilisables. Un message **Calcul en cours** indique l'étape. Sans coordonnées, les tables restent vides.

Les dates soulignées sont cliquables : elles ouvrent une **popup** d'animation (éclipse, conjonction, occultation planète, comète, ombre jovienne). La popup a son propre bandeau **Reculer / − 1 fois / Lecture / + 1 fois / Arrêt**, avec un saut en **secondes**, **minutes** ou **heures**, et l'heure affichée à la seconde. Dans la vue, **W** / **S** zooment. Sur une conjonction, une occultation ou les satellites de Jupiter, **A** / **D** déplacent aussi. Sur une conjonction ou une occultation planète, la case **Étoiles faibles** ajoute les étoiles faibles jusqu'à la magnitude 12 ; l'éclipse solaire reste sur HYG (magnitude ≤ 8). Les étoiles et les satellites de ces vues ont le même portrait que partout : halo coloré, rayon et luminance selon la magnitude et le grossissement. À l'ouverture, les étoiles faibles s'effacent ; zoomer les fait apparaître. Le **survol** d'une étoile, d'une planète, de la Lune, du Soleil ou d'un satellite ouvre la bulle d'infos. Sous 7 points, une planète ou un satellite reste une étoile ; dès 7 points, seul le disque est dessiné. Quand un nom de satellite est affiché, il est sous le satellite, centré sur lui.

Disposition des cases :

| Rangée | Tables |
|--------|--------|
| 1 | **Éclipses lunaires** (type, magnitude, pénombre) · **Éclipses solaires** (type, % du Soleil, altitude) |
| 2 | **Conjonctions Planète – Planète** · **Occultations (Lune–Planète / Planète–Planète)** · **Comètes proches du périhélie (mag ≤ 5)** |
| 3 | **Conjonctions Lune – Planète** · **Occultations Lune – Étoiles (mag ≤ 4)** · **Ombres de satellites sur Jupiter** |

Les deux tables de conjonctions ont un seuil **Séparation max** : boutons 1° / 5° / 10°, ou une valeur de 0,5° à 15°. Défaut : 5°.

Un clic sur une **occultation Lune – étoile** n'ouvre pas la popup : il bascule vers l'onglet **Lune**, 5 minutes avant l'immersion, avec l'étoile étiquetée.

**Clic droit** sur la date d'un événement (y compris le début ou la fin d'une ombre sur Jupiter, et une occultation Lune–étoile) : menu **Enr.Vidéo/Photo**. Une fenêtre séparée s'ouvre, maximisée, fermable par le **X**. Elle ne déplace pas l'horloge commune : les autres écrans restent utilisables. L'instant d'ouverture est **une minute avant** l'heure de la date cliquée, et la visée est centrée sur l'événement (Lune, Soleil, milieu des deux corps, Jupiter ou comète).

Le haut de cette fenêtre montre le ciel local et un sol en perspective, dans la même caméra que les astres. Le ciel, le sol et les étoiles sont dessinés par le GPU, sur carte Intel, AMD ou NVIDIA. Si le GPU est indisponible, le compositeur processeur reprend l'aperçu, la photo et la vidéo. Le paysage PNG est remplacé temporairement : le sol est vert le jour et noir la nuit, avec un léger relief éclairé depuis la direction du Soleil. À l'aube et au crépuscule, cette lumière suit le passage jour-nuit. La couleur du ciel suit la hauteur du Soleil : nuit noire, jour bleu, aube et crépuscule en dégradé. La visibilité suit cette luminosité : de jour, le ciel cache les astres trop faibles, Vénus reste visible, et au crépuscule les étoiles faibles s'effacent avant les brillantes. Une planète trop petite pour un disque garde l'éclat et le halo d'une étoile de même magnitude, avec la couleur de la planète : Jupiter, vers la magnitude −2,5, paraît plus brillante qu'une étoile de magnitude 2. Dès que le disque atteint 7 points, seul le disque est dessiné. Le Soleil est un disque clair entouré d'une lueur. La Lune montre sa phase ; le côté nuit est noir et, de nuit, se confond avec le ciel. Les objets visibles sont dessinés comme en mode réel : étoiles, Soleil, Lune, planètes, satellites, comètes. Le nord de la Lune et des planètes suit le même nord céleste que le champ d'étoiles. À **1×**, le champ est de 55° et les étoiles vont jusqu'à la magnitude 6. La nuit, cette même limite laisse voir Uranus. La molette grossit le ciel et le sol ensemble, sans plafond. **Grossissement de base** ramène à **1×**. Glisser avec le bouton gauche déplace la vue dans toutes les directions ; ce déplacement arrête le suivi de l'objet centré. La limite de magnitude descend linéairement jusqu'à 12 à 80×, puis reste à 12. Un **clic** sur un objet l'entoure en rouge. Le **survol** ouvre la bulle d'infos enrichie : nom, magnitude, couleur, grandeurs du type d'objet, plus azimut et hauteur. Un **double-clic** centre un objet. Échap retire le cercle de sélection. L'objet centré le reste quand l'heure change, et aussi pendant l'enregistrement. À l'ouverture, c'est l'objet de l'événement qui est suivi. Sous l'horizon, ou derrière le sol opaque, un objet n'est pas dessiné. Sans coordonnées observateur, la fenêtre le signale.

Le bandeau du bas règle le temps en **secondes**, **minutes** ou **heures**, sans suivre le pas pendant l'enregistrement. **Photo** enregistre un PNG du ciel seul : taille de la vue, réduite à 2048 pixels de large si elle est plus large. **Lancer** enregistre un MP4 H.264 **1920×1080** à **24 images/s**. Pendant l'enregistrement, le ciel avance en temps réel : une seconde de vidéo est une seconde du ciel. Si le calcul d'une image dépasse 1/24 s, le fichier reste à 24 i/s et l'enregistrement peut durer plus longtemps que la vidéo. **Arrêter** ferme le fichier. Les fichiers vont dans le dossier **`captures`** à côté du programme, nommés `AAAA-MM-JJ_HHMMSS_Nom_N.mp4` ou `.png`. Si ce nom existe déjà, **N** augmente. Photo et vidéo ne contiennent pas les boutons.

### Aurores Boréales

Fond rouge nuit. Cet onglet suit l'**heure actuelle** et la **position IP de l'ordinateur uniquement** (une position manuelle du menu n'est pas utilisée). Pas de bandeau d'animation.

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
| `geo_map_earth.jpg` | Carte de la fenêtre **Emplacement** |

Formats acceptés : **PNG** ou **JPEG**. Les planètes utilisent la longitude 0° **à gauche** de l'image ; la Lune place la longitude 0° **au centre** (face principale au milieu). La carte d'emplacement : longitude −180° à gauche, 0° au centre, nord en haut.

**Relief lunaire (optionnel)** : `moon_bump.png` (ou `.jpg`), en **niveaux de gris**, **plus clair = plus haut**, même cadrage que `moon.png`. Sans ce fichier, la Lune reste lisse à part le terminateur.

Après avoir ajouté ou remplacé une image, **changez de minute ou cliquez dans la vue** pour forcer un nouvel affichage.

### Limites connues

- Un seul instant à la fois (pas de comparaison entre plusieurs dates).
- Les comètes viennent du catalogue MPC courant (éléments képlériens deux-corps, sans forces non-gravitationnelles). Pas d'astéroïdes. Les satellites planétaires montrés sont les plus lumineux de chaque planète ; Neptune n'affiche que Triton.
- Les satellites artificiels utilisent SGP4 et des éléments CelesTrak ; l'erreur croît loin de l'époque. Ce n'est pas un suivi d'observation au dixième de seconde près.
- Leur place est celle d'un atlas amateur (environ une minute d'arc), pas une éphéméride de sonde.
- Les tables d'éphémérides sont des prévisions amateurs pour un site, pas un almanach professionnel. Une position IP n'est pas un GPS d'observatoire. L'écran d'enregistrement dessine le ciel sur le GPU, avec repli sur le processeur si le GPU manque. Une vidéo 1920×1080 peut encore avancer moins vite que le temps réel si l'encodage ou la lecture des pixels limite le débit, tout en restant à 24 images/s.
- Les photos des planètes et de la Lune sont des cartes fixes, sans météo. Sur Jupiter, la Grande Tache rouge suit sa longitude Système II (service JGRS de l'IMCCE) ; le reste de la photo ne change pas. Sans réseau, la dernière longitude enregistrée sert, sinon une dérive de secours.
- L'image du Soleil est le dernier cliché du filtre choisi disponible au moment du téléchargement (souvent différé de quelques minutes), pas une reconstitution pour une date passée. Depuis une autre planète, cette photo ne tourne pas pour montrer l'hémisphère solaire qui lui fait face.
- Les prévisions d'aurores dépendent des flux NOAA / GFZ du moment ; une coupure réseau laisse les dernières valeurs, ou un écran d'attente.
- L'éclairage du relief lunaire accentue les pentes ; il ne calcule pas les ombres profondes dans les cratères. Le côté nuit ne montre pas de cratères éclairés par ce relief.
- Le grossissement de la Lune et du Soleil ne descend pas sous la taille d'ouverture. Très poussé, il adoucit l'image : il n'ajoute pas de détails absents de la carte lunaire ou de la photo SDO.
- **Vues Télescopes** reprend le dessin actuel des disques, mis à l'échelle du grossissement. Le champ apparent change le diamètre du cercle, sans changer la taille de l'objet. L'éclat du disque d'une planète suit la magnitude de l'objet et la pupille de sortie : à même grossissement, 400 mm est nettement plus clair que 50 mm. L'image des planètes reçoit un facteur fixe de ×1,20. Les anneaux de Saturne suivent le Soleil, sans halo. Les anneaux d'Uranus et de Neptune ne sont pas montrés. La Lune reprend la carte, la lumière cendrée et le relief de l'écran **Lune**, sans halo. Son éclat suit la pupille de sortie : à même grossissement, 400 mm est plus clair que 50 mm. Le halo des planètes est le dégradé flouté de leur zone éclairée. Un croissant garde sa forme, avec un halo des deux côtés. Uranus et Neptune n'en montrent pas. Les étoiles et les satellites non résolus ont le même disque coloré que partout : le diamètre suit la magnitude et le grossissement, sans branches. L'ouverture change leur éclat, sans agrandir le halo. À faible grossissement, les magnitudes faibles s'effacent. Tant que le disque d'une planète est trop petit, elle se voit comme une étoile de sa magnitude. Dès que le disque est visible, le halo de l'étoile disparaît. La limite de magnitude suit l'ouverture. Le champ montre aussi les autres planètes et la Lune qui s'y trouvent, avec leurs satellites. Ce n'est pas encore une image d'oculaire avec turbulence. Le catalogue d'étoiles s'arrête à la magnitude 12.
- Calculs pensés pour les usages amateurs (années −100 à 2500) ; ce n'est pas un outil professionnel de mission spatiale.

### Aide rapide

1. Réglez **Position observateur** si besoin (**Modifier…**).
2. Ouvrez **Système Solaire** pour la carte 3D ; cliquez une planète pour son détail depuis la Terre.
3. Ouvrez **Suivi Satellites (Terre)** pour la Terre, la Lune et les satellites artificiels.
4. Réglez la **Date** / **Heure** dans le bandeau (ou **Maintenant**), ou double-cliquez pour le calendrier.
5. Ouvrez **Planètes à l'échelle** pour comparer les tailles et phases.
6. Ouvrez **Lune** pour le détail lunaire et le fond d'étoiles.
7. Ouvrez **Soleil** pour le disque du moment ; choisissez un **Filtre** si besoin.
8. Sous **Soleil**, ouvrez **Vues Télescopes** : choisissez l'objet et les réglages, déplacez le cercle avec **W** / **S** / **A** / **D**, et la vue dans le cercle avec le glisser.
9. Ouvrez **Éphémérides** et cliquez une date pour animer l'événement. Un clic droit ouvre **Enr.Vidéo/Photo**.
10. Ouvrez **Aurores Boréales** pour Kp, vent solaire et prévisions du site IP.
11. Cochez ou décochez **Nord vers le bas** et **Axe du pôle** selon votre habitude.
12. Dans **Animation**, choisissez le saut, puis **Lecture**, **Reculer**, **+ 1 fois** ou **− 1 fois**.
13. Sur **Lune** ou **Soleil**, la molette ou **W** / **S** grossit, le glisser ou **A** / **D** déplace. **Grossissement par défaut** retrouve la taille d'ouverture. Sur **Système Solaire** et **Suivi Satellites (Terre)**, **Q** / **E** tournent la vue dans le plan, **R** / **F** la basculent vers le haut ou vers le bas. Sur **Vues Télescopes**, **W** / **S** / **A** / **D** déplacent le cercle, et le glisser déplace la vue dans le cercle.
14. Dans **Planètes à l'échelle**, choisissez **Vu depuis**, ou double-cliquez une planète pour ses satellites. Depuis une autre planète, double-cliquez la Terre pour voir la Terre et la Lune.

---

## User manual (English)

### Getting started

Open **dubPlanetar**. The window has a left-hand menu and a main sky view. On first launch, the **Système Solaire** (*Solar System*) tab is shown with the current local date and time (rounded to the minute).

**Position observateur** (*observer site*) sits at the bottom of the menu. At launch the app tries IP geolocation (cached under `%LOCALAPPDATA%/dubPlanetar/`, valid 7 days). That site is used for **Éphémérides** tables, the topocentric star field on **Lune**, and other site-based calculations. **Aurores Boréales** always uses the computer's IP location, even if you typed coordinates by hand.

You can browse the **Solar System** in 3D, follow the satellites on **Suivi Satellites (Terre)**, view the planets and the Sun **from another planet** (the Moon stays as seen from Earth), open a planet's **moons** with a double-click when the view is from Earth, or Earth and the Moon when the view is from another planet, hover a sky object for an info bubble (name, magnitude, colour, and the quantities of that object type), read **365-day ephemerides**, record an HD photo or video of an ephemeris event, follow **auroras**, **magnify** and pan the Moon or the Sun, pick a **solar filter** on the Soleil tab, and open **Vues Télescopes** for an eyepiece view of a planet or the Moon. **Grossissement par défaut** restores the opening framing.

### Left menu

**Vues Télescopes** is indented under **Soleil**.

| Button | Purpose |
|--------|---------|
| **Système Solaire** | 3D map of the Solar System (Sun, planets, Moon, and comets). |
| **Suivi Satellites (Terre)** | Earth, Moon, and artificial satellites, geocentric 3D. |
| **Planètes à l'échelle** | Mercury through Neptune on one arcsecond scale. |
| **Lune** | The Moon, large on screen, with the star field and nearby planets. |
| **Soleil** | The Sun right now, on the computer's clock. |
| **Vues Télescopes** | Eyepiece view of a planet or the Moon, for the chosen telescope. |
| **Éphémérides** | 365-day tables of events visible from your site. |
| **Aurores Boréales** | Aurora conditions and forecasts for the IP site. |

Below those buttons, the red **?** opens the [illustrated manual](https://creations-daniel-dube.github.io/dubplanetar/documentation/) in the browser. This needs an Internet connection.

**Date**, **time**, and **animation** live in the bottom bar on **Système Solaire**, **Suivi Satellites (Terre)**, **Planètes à l'échelle**, **Lune**, and **Vues Télescopes**. **Éphémérides** uses the same clock as the start of its 365-day window.

At the bottom of the menu, **Position observateur** shows the city (or “Position manuelle”) and the coordinates. **Modifier…** opens **Emplacement**.

### Observer site

**Modifier…** opens **Emplacement**:

- Earth map (`geo_map_earth.jpg`, longitude −180° on the left, 0° at the centre). **Wheel** or **W** / **S**: zoom (up to ×16). **Drag** or **A** / **D**: pan. **Click**: place the red marker. Hold a key for continuous motion. While a latitude or longitude field is being edited, letters stay in that field.
- Buttons **−**, **+**, **Vue entière**.
- **Latitude** (−90°…+90°) and **Longitude** (−180°…+180°), four decimals.
- **Appliquer** saves a manual site (local cache). **Géolocalisation IP** runs a fresh network lookup. The close box or **Escape** dismisses the window.

Disks stay lit so phase, maps, and relief remain visible. Planets are clearly brighter, and the Moon brighter still.

### Date, time, and animation

The bottom bar is the **shared clock** for **Système Solaire**, **Suivi Satellites (Terre)**, **Planètes à l'échelle**, **Lune**, and **Vues Télescopes**. Whatever you set here applies at once to those views, and is also the start of the **Éphémérides** 365-day tables. The **Soleil** tab ignores it and stays on the computer's current date and time. **Aurores Boréales** does not use this clock.

**Right — Date**

- Section **Date**, then **Heure** (0–23) and **Minute** (0–59).
- **Maintenant** (*Now*): reset to current local time (minute truncated).
- The green line shows **local time** and **UTC**.
- **Double-click** that line to open a calendar (French months, Mon…Sun grid) and change day, month, or year (**−100** to **2500**). An **AAAA-MM-JJ** field accepts direct entry (optional zeros, negative years allowed); **OK** or **Enter** apply it. Invalid dates are clamped automatically.

**Left — Animation**

- **Reculer** plays backward, **− 1 fois** steps backward once, **Lecture** plays forward, **+ 1 fois** steps forward once, **Arrêt** stops on the first click. The active direction is green. The first step is immediate, then one step every 0.7 s once the picture is on screen.
- While a picture is prepared, **Génération en cours...** appears in the center. The previous picture stays up, and Stop, the menu, and the date stay usable.
- **Saut**: a count and a unit. Minutes 1–60, hours 1–24, days 1–365, months 1–12, years 1–10. On **Suivi Satellites (Terre)**, **Secondes** (1–60) is also offered, to follow satellites. The opening step is **1 day**.
- Hour and minute stay put during a day, month, or year step. A day that does not exist in the target month lands on the last day of that month.
- Playback stops at year **−100** and year **2500**.
- **Soleil**, **Éphémérides**, and **Aurores Boréales** have no bar. Switching tabs does not stop playback.

### Solar System

**3D** view of the Solar System at the chosen instant, drawn by the GPU graphics engine. The Sun is a light source at the centre. From far away it reads as a very bright star, around magnitude −5: tight core, short halo, and four diffraction spikes, brighter than Venus. It is no longer a white disk. Once the orbits of Earth and Mars are readable, the halo stays inside them. Zooming in melts the star gradually into the solar disk: the spikes fade and the core grows over several wheel notches. The **Luminosité Soleil** slider starts at 8. A planet passing in front hides it. Textured planets, rings, the Moon, and comets are lit by that light. The Moon is drawn near the Earth: its diameter follows the displayed Earth scale, and its centre sits **2 displayed Earth radii** from the Earth's centre, in the true direction. Its orbit, light gray like the planet orbits, follows **Orbites des planètes**. Bright enough comets (magnitude ≤ 5) show a nucleus and tails; fainter ones are small visible points, smaller as the magnitude fades. French labels, HYG stars (magnitude ≤ 8) on the celestial sphere, with the same coloured halo as the other screens. Faint stars stay discreet. Zooming the map does not change the size or brightness of this background.

**Comets**

At launch a background thread loads the MPC **AllCometEls.txt** catalog (cached under `%LOCALAPPDATA%/dubPlanetar/`, refreshed if older than 7 days). On **Système Solaire**, only comets with perihelion in **[−3 months, +12 months]** around the displayed date (or still near the Sun, `r ≤ 8 AU`), excluding **SOHO** fragments, are drawn — also filtered by the magnitude slider and the **Comète périodique** checkbox (off by default: periodics stay hidden). A yellow banner **Traitement des comètes en cours...** shows while the catalog loads. **Click** a comet for its detail window.

At the top centre: **comet search** (catalog excluding SOHO, perihelion between years **−100** and **2500** — the calendar range). Type a name or designation, sort by **Nom** or **Périhélie** (newest first), then pick an entry: the bar date jumps to perihelion day (animation stops) and the view centres on that comet (detail window). The chosen comet stays drawn even outside the usual map filter; display checkboxes and the magnitude slider are adjusted so it remains visible.

**Controls**

- **Scroll wheel** or **W** / **S**: zoom. **W** moves closer, **S** moves away.
- **Right-drag**: rotate (yaw / pitch). **Q**: counterclockwise. **E**: clockwise. **R**: rotate up. **F**: rotate down.
- **Left-drag**: pan. **A** / **D**: left / right.
- Hold a key for continuous motion. Pan **A** / **D** and rotations **Q** / **E** / **R** / **F** slow down as zoom brings an object closer. While the comet search field is focused, letters stay in that field.
- **Click** (no drag) on a planet, or on the Moon: opens **« {planet} vue depuis la Terre »** (phase, map, rings when applicable, North / Pole-axis checkboxes). If the pointer is on the Earth's disk, the Earth keeps priority over the Moon. Escape closes it.
- **Click** a comet: opens its detail window.
- **Hover** a planet, Earth, the Moon, the Sun, a comet, or a HYG star (magnitude ≤ 8): info bubble. A nearer object wins over a star behind it. The bubble hides while dragging. Clicks stay as they are.
- **Afficher les comètes** (on by default).
- **Orbites des planètes** (on by default). Planet orbits and the Moon's orbit are light gray. Unchecked, the orbits hide and the planets and the Moon stay visible.
- **Étiquettes planètes** (on by default): names of the Sun, the planets, and the Moon. Unchecked, those names hide and the objects stay visible.
- **Orbites des comètes** (on by default). Comet orbits are dark steel blue. Unchecked, the orbits hide and the comets stay visible. The box is disabled while **Afficher les comètes** is unchecked.
- **Étiquettes comètes** (on by default): a comet name when its estimated magnitude is 7 or brighter. Unchecked, those names hide and the comets stay visible. The box is disabled while **Afficher les comètes** is unchecked.
- **Magnitude ≤** slider (default 12; fainter comets are hidden).
- **Luminosité Soleil** slider (default 8; halo intensity, and close up its size).
- **Comète périodique** (off by default), on the next line, under **Afficher les comètes**.
- **Grossissement par défaut**: restores opening zoom, pan, and orientation (top-down ecliptic).
- Scale bar in AU.

This view follows the shared date and animation bar.

### Satellite tracking (Earth)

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
- **Click** a dot: select it. The selected orbit is drawn in cyan.
- **Hover** a satellite, Earth, or the Moon: info bubble (for a satellite: type, NORAD, altitude, inclination, epoch, and age). The hovered name stays visible. The bubble hides while dragging.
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

- Solar phase: the day side is lit by the Sun, the limb darkens a little, the terminator is softened. The night side stays dark and hides the stars behind the disk. On Earth seen from another planet, the Moon leaves a faint earthshine. Venus horns stretch a little in a crescent.
- Stars use the same portrait everywhere: a coloured disk, with no separate white core and no spikes. Radius and luminance come from magnitude and field of view, from Stellarium's `computeRCMag`, with a fixed night-eye adaptation. A narrower field enlarges the stars. At magnification 1, around 55°, faint magnitudes fade: a magnitude 6 star is already discreet, and past about magnitude 7 the star is no longer drawn. Zooming, or raising telescope magnification, then reveals fainter stars, up to the catalogue and the aperture limit. On **Système Solaire**, the star background stays at magnification 1: zooming the map does not change it. At the telescope, aperture changes the star brightness, halo and centre, without enlarging the halo. A 400 mm scope shows a clearly brighter star than a 50 mm. The halo follows Stellarium's soft disk: a bright star clearly covers more room than a faint one. B−V colour tints the halo (HYG and faint stars): blue-white for hot stars, orange for cool ones; the info swatch uses the same tint; missing B−V stays pale. There is no atmospheric extinction and no light pollution. The halo is generated in memory. Outside the telescope, the view is naked-eye. A planet disk under 7 points is drawn as a star of its magnitude; from 7 points, only the disk remains.
- **Hover** a sky object: a dark bubble with a green edge, rebuilt continuously. It hides as soon as the pointer leaves the object, and while dragging. A nearer object wins over a star behind it. Clicks stay as they are (detail, selection, double-click, tracking). By type: **star** — **name** (IAU proper name when known, otherwise Bayer/Flamsteed, otherwise HIP or Gaia), **magnitude**, and **colour** (swatch + B−V); **planet / Earth** — name, magnitude, swatch, distance in AU, apparent diameter, illuminated %, phase angle, sub-observer latitude, pole axis, bright limb; on **Planètes à l'échelle**, the reminder **Double-clic : satellites** when that window is available; **Moon** — name, magnitude, swatch, distance in km, diameter in ′, illuminated %, phase (name and angle), sub-Earth latitude; **Sun** — name, magnitude −26.7, swatch, distance in AU, diameter in ′, full disk, and the SDO filter on the **Soleil** tab; **comet** — name / designation, estimated magnitude, r, Δ, H, n; **natural satellite** — name, planet, magnitude, swatch, apparent diameter, illuminated % when relevant; **artificial satellite** — name, type, NORAD, altitude, inclination, epoch, and age. On topocentric views (capture window, **Lune** when the site is known): azimuth and altitude as well. Same gesture on **Planètes à l'échelle**, **Lune**, **Soleil**, **Vues Télescopes**, planet detail, moons, comet detail, ephemeris popups, **Système Solaire** (including HYG stars, magnitude ≤ 8), and **Suivi Satellites**.
- Display factors live in [`src/parametres_visuels.rs`](src/parametres_visuels.rs), under the heading **Paramètres visuelles du logiciel**. Star scales are **1.0**, the Stellarium defaults: the absolute scale enlarges every star, the relative scale emphasises the brighter ones. Brightness factors for planets, moons of planets, and the Moon are **1.0** to keep the current look; **2.0** doubles that quantity. The **Système Solaire** map uses the same star portrait, frozen at magnification 1. Only the brighter stars stay clear, and zooming the map does not change them. The Moon brightness on the **Lune** screen does not use the Moon factor of the other screens. Rebuild the program after changing a factor.
- Blue line: planet **north pole axis** (when the checkbox is on).
- **Saturn** and other ringed worlds: rings when geometry allows; simplified ring shadow at some angles.
- Without custom images: solid representative colors.
- With custom maps: equirectangular texture, north up on the map.

**Checkboxes**

- **Nord vers le bas** (*North down*) — unchecked (default): north at the top. Checked: north at the bottom, as in many astronomical telescopes; labels stay upright.
- **Axe du pôle** (*Pole axis*) — off by default. On: draws the blue axis line.
- **Étoiles faibles** (*Faint stars*) — on by default. Adds stars fainter than magnitude 8 and down to magnitude 12 (embedded catalog from Gaia / Hipparcos). Unchecked: HYG only (magnitude ≤ 8). The same box applies to **Lune**, planet detail, moons, and conjunctions / occultations.

**List — Vu depuis** (*Seen from*)

- Default: **Earth**. Mercury through Neptune keep their usual places.
- Another planet: the view is from that planet. It leaves the screen and **Earth** takes its cell, with diameter, phase, and orientation recomputed.
- The same choice applies to the **Soleil** tab. The Moon stays as seen from Earth.

**Mouse hover**

Hover a disk, a planet point, or a field star: the common info bubble appears. For a planet it shows name, magnitude, swatch, distance, diameter, illuminated %, phase angle, sub-observer latitude, pole axis, and bright limb. When the satellite window is available, the bubble also says **Double-clic : satellites**.

**Double-click — satellites**

When **Vu depuis** is Earth, double-click Mercury, Venus, Mars, Jupiter, Saturn, Uranus, or Neptune to open a window. Mercury and Venus have no moons, so the window shows the planet alone in its star field.

When **Vu depuis** is another planet, only a double-click on **Earth** opens the window. It shows Earth and the Moon as seen from that planet: separation, diameters, phases, and orientations.

The planet is drawn as on the grid (phase, map, rings, axis if requested). Its brightness follows its magnitude, as in **Vues Télescopes**: Jupiter, around magnitude −2.4, is the brightest disk, with its halo. Moons, stars, comets, and other planets still too small for a disk use the same portrait as the eyepiece: coloured halo, core, radius, and luminance from the magnitude. The window’s real field sets the magnification of that portrait, without the narrow field that used to swell the points. Jupiter stays brighter than its moons. The field background shows HYG **stars** down to magnitude 8, plus faint stars down to magnitude 12 when **Étoiles faibles** is checked, projected in the same celestial plane. Catalog stars and faint moons, including Titan, stay visible without zooming. Zooming enlarges the disks and the separations, and narrows the field: stars and moons that are still points then grow as they do in the telescope view. **Hovering** a star, the planet, a moon, or a comet opens the info bubble. The planet disk hides the stars, including on the unlit side. Other planets, Earth, and the Moon appear when they are in the field, behind the disk if they are farther, in front if they are closer. Current-catalog comets, excluding SOHO fragments, are drawn the same way, down to magnitude 8 or 12 according to **Étoiles faibles**; the name is written when the magnitude is 7 or brighter. Around the planet, the brightest moons sit at their true places:

| Planet | Satellites |
|--------|------------|
| Earth | Moon (only when seen from another planet) |
| Mars | Phobos, Deimos |
| Jupiter | Io, Europa, Ganymede, Callisto |
| Saturn | Tethys, Dione, Rhea, Titan, Iapetus |
| Uranus | Miranda, Ariel, Umbriel, Titania, Oberon |
| Neptune | Triton (the others are too faint) |

The opening field contains the widest orbit, so the moons are stars ranked by magnitude. With no moon, the opening field is four planet diameters. The scroll wheel, or **W** / **S**, zooms without changing separations or diameters. **A** / **D** pan the view. Once a moon reaches 7 points, it becomes a disk with its phase, without the star halo. A moon behind the planet, or in its shadow, disappears. On Jupiter and Saturn the moon's shadow is drawn on the disk when it falls on the visible face. Fainter than magnitude 16, the point is not drawn. When **Noms des satellites** is checked, the name sits under the moon, centred on it.

The window follows the date and the animation. It uses **Nord vers le bas**, **Axe du pôle**, **Étoiles faibles**, and **Noms des satellites**. The close box or Escape dismisses it. Changing **Vu depuis** closes it too.

### Moon

Same date and time as the planets, with a **single disk** as large as the frame allows. A Moon of **35′** fills it; a more distant Moon is drawn smaller (a supermoon near perigee, a smaller one at apogee). The field shows HYG **stars** (magnitude ≤ 8) and, when **Étoiles faibles** is checked, faint stars down to magnitude 12, aligned on the Moon as seen from the observer site (topocentric once coordinates are known). Their portrait is the same everywhere: a B−V coloured halo, with radius and luminance from magnitude and magnification. At opening zoom, faint stars fade; zooming reveals them. **Hovering** the disk, a nearby planet, or a star opens the info bubble. The disk hides the stars behind it, including the unlit side. Mercury through Neptune appear when they are in the field, at their topocentric place once the site is known. A planet farther than the Moon passes behind the disk; a closer planet passes in front. Under 7 points, the planet is a star of its magnitude; from 7 points, it is a disk with its phase.

**Header**: title, date, **Nord vers le bas**, **Axe du pôle**, and **Étoiles faibles** checkboxes. While the wheel moves, a green circle follows the zoom; the detailed image is rebuilt only when the gesture stops.

**Labels**: name, diameter in **arcminutes** (′), illuminated %.

**Magnification**: with the pointer over the picture, the scroll wheel or trackpad, or **W** / **S**, enlarges the disk up to **eight times** the opening size. It cannot be drawn smaller than that size. **Drag** or **A** / **D** pans within the frame. Drag still pans vertically. The green circle also follows keyboard zoom; the detailed image is rebuilt only when the gesture stops. **Grossissement par défaut** returns to that size and recenters; it is inactive when you are already there. The magnification is kept if you switch tabs.

**Optional relief**: with a grayscale height map `moon_bump` (see below), slopes catch sunlight near the **terminator** more strongly. The unlit side does not show those craters as if they were in sunlight. This is slope shading, not ray-traced crater shadows.

**Hover**: name, magnitude, swatch, distance (km), diameter (′), illuminated %, phase (name and angle), sub-Earth latitude. When the site is known, azimuth and altitude as well.

From **Éphémérides**, a click on a **Moon–star** occultation opens this tab **5 minutes before** immersion, with the star name (proper name or HIP) and the animation step in **seconds** (30 s).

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

With any filter other than **Lumière visible**, **Vu depuis** is disabled and the viewpoint is forced to Earth.

On each launch (or filter change) the app downloads the matching image and keeps the useful disk. The Sun has no phase, so the circle is always full. Its on-screen size follows the **true distance from the chosen planet to the Sun**, with the Sun as seen from **Mercury** as the reference: that disk fills the frame, and the other planets are smaller in the same ratio. The caption under the disk keeps the real diameter in arcminutes. From Earth it is slightly larger in early January, at perihelion, than in early July, at aphelion (about 3%). From Neptune the disk becomes very small. The photo stays the one taken from Earth: only the size changes.

**Magnification**: the same gesture as on the Moon (wheel, **W** / **S**, drag, **A** / **D**), and the same **Grossissement par défaut** button (zoom + pan). The opening size is the Mercury-fills-frame scale above. Zoom makes the SDO photo larger; it does not invent a sharper one.

**Header**: title, computer time, image source, and the **Nord vers le bas** checkbox (a 180° turn; labels stay upright). The subtitle reminds you: use the wheel or **W** / **S** to zoom, drag or **A** / **D** to pan.

**Under the disk**: name, diameter in **arcminutes** (′), distance in astronomical units.

**Hover** the disk: info bubble (name, magnitude −26.7, swatch, distance in AU, diameter in ′, full disk, chosen filter).

If the network is down, the last saved image is shown again. With no saved image, a plain fallback disk is drawn at the same scale.

### Telescope views

Under **Soleil**, **Vues Télescopes** shows a planet or the Moon as in an eyepiece, seen from Earth. The screen follows the shared clock: on opening, the date is the software's current instant, and the bottom bar keeps applying afterwards.

**Header**: title, local date, then six lists. Defaults are aperture 254 mm, focal length 1250 mm, eyepiece 15 mm, apparent field 52°, no Barlow, and the Moon. Aperture choices run from 30 to 400 mm, including 70, 80, 90 and 115 mm. Focal lengths run from 14 to 3910 mm, including 20, 28, 35, 50, 70, 100, 200 and 300 mm. Eyepieces run from 4 to 40 mm. Apparent fields are 40, 50, 52, 60, 68, 70, 82, and 100°. Options are none, or a 2×, 3×, or 5× Barlow. Objects are Mercury through Neptune, plus the Moon. Aperture and focal length are chosen separately. **Nord vers le bas** and **Étoiles faibles** stay available. A planet image receives a fixed factor of ×1.20. Each star has the same coloured disk as on the other screens, with no spikes. Halo diameter follows magnitude and magnification. Aperture changes the halo and the centre: a 400 mm scope shows a clearly brighter star than a 50 mm, without a wider halo. At low magnification, faint stars stay discreet or disappear. Higher magnification reveals them, without going past the aperture limit or the catalogue. A brighter magnitude keeps a wider halo. The colour comes from the catalogue B−V index (HYG and faint): blue-white for hot stars, orange for cool ones; the info swatch uses the same tint; missing B−V stays pale. **Hovering** the target, a moon, a guest, or a star opens the info bubble. There is no **Axe du pôle** checkbox: this view does not draw the blue axis.

**In the centre**, a circle fills the useful height. It is the field of view, with an opaque very dark red rim. The circle diameter is the true field. The object is drawn as on **Planètes à l'échelle** or **Lune**, but its size follows that field. Saturn's rings follow sunlight like the surface: the lit face is bright, the far face and the planet's shadow stay dark. The rings have no halo. Uranus's and Neptune's rings are not drawn. At high magnification the disk can overflow and be cut by the circle; at low magnification it sits smaller in the centre. While that disk is too small to see, the planet is drawn as a star of its own magnitude, with the planet colour. Venus, near magnitude −4.5, then appears as a very bright star and dominates the field, even with a 40 mm eyepiece. Once the disk reaches 7 points, the view switches to the disk and its phase. The star halo then disappears: the two drawings are no longer mixed. This applies to Mercury, Venus, Mars, and the other planets. A planet disk's brightness follows the object's **magnitude** first, then the **exit pupil** (aperture / magnification). At the same magnification, a 400 mm scope shows Venus or Jupiter clearly brighter than a 50 mm scope. A planet disk is brighter than in the normal view, especially at large aperture. Its lit surface keeps the same brightness from the centre to the limb. The ×1.20 factor applies to the whole disk. The phase still shows the terminator. Jupiter, near magnitude −2, stays much brighter than its moons, near magnitude 5. The Moon is drawn as on the **Lune** screen: the same phase, map, earthshine, and relief when a map is present. Its brightness follows the exit pupil: at the same magnification, a 400 mm scope shows a brighter Moon than a 50 mm scope. Once the exit pupil reaches 7 mm, brightness levels off. It has no halo. The planet halo is the blurred glow of the illuminated region: a copy of the image is blurred, then laid on with Lighten around the disk. A crescent keeps the crescent shape, and the halo shows on both sides, on the limb and along the terminator. A full disk has a round halo. Brighter objects have a stronger halo. Uranus and Neptune show none. High magnification darkens the disk, without making Jupiter fainter than its moons. The exit pupil cannot make the disk brighter than the naked-eye view: above 7 mm, brightness levels off. Mars, Jupiter, Saturn, Uranus, and Neptune also show their moons, in place, without names. A moon fainter than the telescope's limiting magnitude is not drawn, and neither is its shadow. While it stays a point, its brightness follows its magnitude and the aperture, like a star. Once it becomes a disk, its brightness follows the exit pupil: at the same magnification, a 400 mm scope shows it brighter than a 50 mm scope. Jupiter's moons, already bright in 12×60 binoculars, stay clear points in a 200 mm or 400 mm scope. Changing the object recentres the pointing. The field also shows the other planets and the Moon when they fall inside it, with their moons, at the same scale. During a conjunction, pointing at Mars therefore still shows Jupiter if it is inside the circle.

Stars use the same scale. The disk hides them on the day side and on the night side. Their look follows magnitude and magnification: a brighter star has a wider halo, and low magnification fades the faint stars. Aperture decides which faint stars appear, and it changes the brightness of the stars already visible: a 50 mm scope shows them fainter than a 400 mm scope, without changing their diameter. A star fainter than the telescope's limiting magnitude is not drawn. That limit is `6.5 + 5 log10(aperture / 7 mm)`: about 10.8 for 50 mm, about 14.3 for 254 mm. The catalogue stops at magnitude 8, or 12 when **Étoiles faibles** is checked. Beyond that, the software cannot show stars even if the telescope would reach them.

**W** / **S** / **A** / **D** move the field-of-view circle on the screen: up, down, left, and right. The circle stays inside the view. A left drag does not move the circle: it only moves the view inside the circle, with the gesture. The circle moves faster at low magnification. At high magnification it slows less sharply, and drag still crosses the disk. These keys do not change magnification.

**Under the circle**, recomputed whenever a list changes: f-ratio, Dawes resolution `116 / aperture` in arcseconds, light gain versus a 7 mm naked-eye pupil, magnification, exit pupil, true field, limiting magnitude, then the object name, apparent diameter, illuminated percentage, and magnitude. With the opening settings the magnification is about 83× and the true field about 37′, so a Moon of about 30′ nearly fills the circle.


### Ephemerides

Tables covering **365 days** from the shared clock, for events **visible from your coordinates**. The header repeats Date / Hour / Minute / **Maintenant**. Recalculation happens on first visit, when the **calendar day** changes, or when the observer site changes. Changing only the hour or minute does not restart the job. While an event popup is open, the tables keep their original start day.

The job runs in the background: other tabs stay usable. A **Calcul en cours** message names the current step. With no coordinates, the tables stay empty.

Underlined dates are clickable: they open an **animation popup** (eclipse, conjunction, planetary occultation, comet, Jovian shadow). The popup has its own **Reculer / − 1 fois / Lecture / + 1 fois / Arrêt** bar, with a step in **seconds**, **minutes**, or **hours**, and the time shown to the second. In the view, **W** / **S** zoom. On a conjunction, an occultation, or Jupiter's moons, **A** / **D** also pan. On a conjunction or planetary occultation, **Étoiles faibles** adds faint stars down to magnitude 12; the solar eclipse stays on HYG (magnitude ≤ 8). Stars and moons in these views use the same portrait as everywhere: a coloured halo, with radius and luminance from magnitude and magnification. At opening zoom, faint stars fade; zooming reveals them. **Hovering** a star, a planet, the Moon, the Sun, or a moon opens the info bubble. Under 7 points, a planet or moon stays a star; from 7 points, only the disk is drawn. When a moon name is shown, it sits under the moon, centred on it.

| Row | Tables |
|-----|--------|
| 1 | **Éclipses lunaires** (type, magnitude, penumbra) · **Éclipses solaires** (type, % of the Sun, altitude) |
| 2 | **Conjonctions Planète – Planète** · **Occultations (Lune–Planète / Planète–Planète)** · **Comètes proches du périhélie (mag ≤ 5)** |
| 3 | **Conjonctions Lune – Planète** · **Occultations Lune – Étoiles (mag ≤ 4)** · **Ombres de satellites sur Jupiter** |

Both conjunction tables have a **Séparation max** threshold: 1° / 5° / 10° buttons, or a value from 0.5° to 15°. Default: 5°.

A click on a **Moon–star occultation** does not open the popup: it switches to the **Lune** tab, 5 minutes before immersion, with the star labelled.

**Right-click** the date of an event (including the start or end of a shadow on Jupiter, and a Moon–star occultation): menu **Enr.Vidéo/Photo**. A separate window opens, maximized, and closes with **X**. It does not move the shared clock, so the other screens stay usable. Opening time is **one minute before** the clicked date, and the view is centred on the event (Moon, Sun, midpoint of the two bodies, Jupiter, or the comet).

The top of that window shows the local sky and a perspective ground, in the same camera as the objects. The sky, ground, and stars are drawn by the GPU, on Intel, AMD, or NVIDIA. If the GPU is unavailable, the CPU composer takes over the preview, the photo, and the video. The PNG landscape is replaced for now: the ground is green by day and black by night, with a slight relief lit from the Sun's direction. At dawn and dusk, that light follows the day-night passage. Sky colour follows the Sun's altitude: black night, blue day, dawn and twilight gradients. Visibility follows that brightness: by day the sky hides objects that are not bright enough, Venus stays visible, and at twilight the fainter stars fade before the brighter ones. A planet too small for a disk keeps the brightness and halo of a star of the same magnitude, with the planet's colour: Jupiter, around magnitude −2.5, looks brighter than a magnitude 2 star. Once the disk reaches 7 points, only the disk is drawn. The Sun is a bright disk with a glow around it. The Moon shows its phase; the night side is black and, at night, blends into the sky. Visible objects use the real-mode drawing: stars, Sun, Moon, planets, moons, comets. The Moon and the planets keep the same celestial north as the star field. At **1×**, the field is 55° and stars go down to magnitude 6. At night, that same limit keeps Uranus visible. The wheel zooms sky and ground together, with no upper cap. **Grossissement de base** returns to **1×**. Dragging with the left button pans in every direction; that pan stops tracking the centred object. The magnitude limit falls linearly to 12 at 80×, then stays at 12. A **click** on an object rings it in red. **Hovering** opens the enriched info bubble: name, magnitude, colour, type-specific quantities, plus azimuth and altitude. A **double-click** centres an object. Escape clears the selection ring. The centred object stays centred when the time changes, including while recording. On opening, the event object is the one tracked. Below the horizon, or behind the opaque ground, an object is not drawn. With no observer site, the window says so.

The bottom bar steps time in **seconds**, **minutes**, or **hours**, and that step is ignored while recording. **Photo** saves a PNG of the sky alone: the view size, reduced to 2048 pixels wide if it is wider. **Lancer** records an H.264 MP4 at **1920×1080** and **24 frames/s**. While recording, the sky advances in real time: one video second is one sky second. If one frame takes longer than 1/24 s, the file stays at 24 fps and the recording can last longer than the video. **Arrêter** closes the file. Files go to the **`captures`** folder next to the program, named `AAAA-MM-JJ_HHMMSS_Nom_N.mp4` or `.png`. If that name already exists, **N** increases. Photos and videos do not include the buttons.

### Aurora borealis

Night-red background. This tab follows **current time** and the **computer IP location only** (a manual menu site is not used). There is no animation bar.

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
| `geo_map_earth.jpg` | Map in the **Emplacement** window |

**PNG** or **JPEG**. Planets: longitude 0° at the **left** edge of the map. Moon: longitude 0° at the **center** (near side centered). Site map: longitude −180° on the left, 0° at the centre, north up.

**Optional Moon relief**: `moon_bump.png` or `.jpg`, grayscale, **brighter = higher**, same framing as `moon.png`. Without it, the Moon uses smooth lighting only.

After adding or changing a file, **change the time by one minute or click the view** to refresh.

### Known limits

- One instant at a time (no multi-date comparison).
- Comets use the current MPC catalog (two-body Kepler elements; no non-gravitational forces). No asteroids. The planetary moons shown are the brightest of each planet; Neptune shows only Triton.
- Artificial satellites use SGP4 and CelesTrak elements; error grows away from the epoch. This is not tenth-of-a-second tracking for an observing run.
- Their places are amateur-atlas accuracy (about one arcminute), not a spacecraft ephemeris.
- Ephemeris tables are amateur forecasts for a site, not a professional almanac. An IP location is not observatory GPS. The recording screen draws the sky on the GPU, and falls back to the CPU if the GPU is missing. A 1920×1080 video may still run slower than real time if encoding or pixel readback limits the rate, while the file stays at 24 frames/s.
- Planet and Moon textures are static, with no weather. On Jupiter the Great Red Spot follows its System II longitude (IMCCE JGRS service); the rest of the photo does not change. Offline, the last saved longitude is used, or a fallback drift.
- The Sun picture is the latest frame for the chosen filter at download time (often a few minutes behind), not a reconstruction for a past date. From another planet, that photo does not rotate to the solar hemisphere facing that planet.
- Aurora forecasts depend on the current NOAA / GFZ feeds; a network drop keeps the last values, or a waiting screen.
- Lunar bump shading exaggerates slopes; it does not model deep crater shadowing. The night side does not show craters lit by that relief.
- Moon and Sun magnification cannot go below the opening size. Pushed far, it softens the picture: it does not add detail that is not in the lunar map or the SDO photo.
- **Vues Télescopes** reuses the current disk drawings, scaled to the true field. A planet disk's brightness follows the object's magnitude and the exit pupil: at the same magnification, 400 mm is clearly brighter than 50 mm. Planet images receive a fixed factor of ×1.20. Saturn's rings follow the Sun, with no halo. Uranus's and Neptune's rings are not shown. The Moon keeps the map, earthshine, and relief of the **Lune** screen, with no halo. Its brightness follows the exit pupil: at the same magnification, 400 mm is brighter than 50 mm. The planet halo is the blurred glow of the illuminated region. A crescent keeps its shape, with a halo on both sides. Uranus and Neptune show none. Stars and unresolved moons have the same coloured disk as everywhere: diameter from magnitude and magnification, with no spikes. Aperture changes their brightness, without enlarging the halo. At low magnification, faint magnitudes fade. While a planet disk is too small, the planet appears as a star of its magnitude. Once the disk is visible, the star halo disappears. The magnitude limit follows the aperture. The field also shows the other planets and the Moon that fall inside it, with their moons. It is not yet an eyepiece image with seeing. The star catalogue stops at magnitude 12.
- Suited to amateur use (years −100 to 2500), not professional mission planning.

### Quick workflow

1. Set **Position observateur** if needed (**Modifier…**).
2. Open **Système Solaire** for the 3D map; click a planet for its Earth-based detail.
3. Open **Suivi Satellites (Terre)** for Earth, Moon, and artificial satellites.
4. Set **Date** / **Heure** in the bottom bar (or **Maintenant**), or double-click for the calendar.
5. Open **Planètes à l'échelle** to compare sizes and phases.
6. Open **Lune** for the Moon and the star field.
7. Open **Soleil** for the Sun as it is now; pick a **Filtre** if you like.
8. Under **Soleil**, open **Vues Télescopes**: pick the object and the optics, move the circle with **W** / **S** / **A** / **D**, and move the view inside the circle by dragging.
9. Open **Éphémérides** and click a date to animate the event. A right-click opens **Enr.Vidéo/Photo**.
10. Open **Aurores Boréales** for Kp, solar wind, and IP-site forecasts.
11. Toggle **Nord vers le bas** and **Axe du pôle** to match your habit.
12. In **Animation**, set the step, then press **Lecture**, **Reculer**, **+ 1 fois**, or **− 1 fois**.
13. On **Lune** or **Soleil**, the wheel or **W** / **S** magnifies, and drag or **A** / **D** pans. **Grossissement par défaut** restores the opening size. On **Système Solaire** and **Suivi Satellites (Terre)**, **Q** / **E** turn the view in plane, **R** / **F** tilt it up or down. On **Vues Télescopes**, **W** / **S** / **A** / **D** move the circle, and drag moves the view inside the circle.
14. On **Planètes à l'échelle**, choose **Vu depuis**, or double-click a planet for its moons. From another planet, double-click Earth to see Earth and the Moon.

---

## Licence

Voir le dépôt pour les conditions de distribution. Les cartes d'images que vous ajoutez localement restent sous **votre** responsabilité (droits d'auteur et sources).

Le fond d'étoiles des vues SIM (satellites, conjonction / occultation, éclipse solaire), de **Système Solaire** et de **Lune** utilise un extrait (magnitude ≤ 8) de la base **HYG** (Hipparcos / Yale / Gliese), © David Nash / Astronomy Nexus, licence [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/), avec noms propres IAU, désignations Bayer/Flamsteed et indices B−V.

Les étoiles plus faibles (magnitude supérieure à 8 et jusqu'à 12), affichées sur **Lune**, **Planètes à l'échelle**, le détail d'une planète, les satellites et les conjonctions / occultations, proviennent du catalogue **Gaia DR3** (avec données **Hipparcos** pour les plus brillantes), filtrées comme dans Stellarium *hip_gaia3* (`stars_2` à `stars_4`), avec **identifiant Gaia** (ou HIP) et **B−V**. Données © ESA / Gaia / DPAC (https://www.cosmos.esa.int/gaia) ; compilation compacte embarquée, sans téléchargement pour l'utilisateur. **Système Solaire** reste sur HYG ; le survol d'une de ces étoiles ouvre la bulle d'infos.

Pour régénérer `data/hyg_mag8.csv` : `python scripts/rebuild_hyg_mag8.py`. Pour `data/faint_mag12.bin` et `data/star_names.fab` : `python scripts/build_faint_stars_catalog.py --stellarium-dir "D:\\Program Files\\Stellarium\\stars\\hip_gaia3"` (ou `%AppData%\\Stellarium\\stars\\hip_gaia3`). Ajoutez `--download-missing` si `stars_4` n'est pas encore sur le disque.

Les éléments des satellites artificiels viennent de **CelesTrak**. Les données d'aurores viennent de **NOAA SWPC** et **GFZ**. Le catalogue de comètes vient du **Minor Planet Center**.

*Creations-Daniel-Dube*
