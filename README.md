# dubPlanetar — Mini simulateurs Système Solaire

**Version 1.2.20261205**

Application de bureau pour visualiser les planètes, la Lune et le Soleil telles qu'elles apparaîtraient dans un télescope, avec les vraies tailles angulaires. Les planètes et la Lune montrent aussi leur phase, à l'instant choisi. Le Soleil suit l'heure de l'ordinateur.

On peut en outre :

- parcourir le **Système Solaire** en vue 3D (orbites, zoom, rotation, pan), voir les **comètes** proches du périhélie, et ouvrir le détail d'une planète ou d'une comète d'un clic ;
- regarder les planètes et le Soleil **depuis une autre planète** que la Terre (la Lune reste vue de la Terre) ;
- ouvrir, par un double-clic, les **satellites** de Mars, Jupiter, Saturne, Uranus et Neptune, quand la vue est depuis la Terre ;
- **grossir** la Lune et le Soleil à la molette (et les déplacer en glissant), puis revenir à la taille d'ouverture avec **Grossissement par défaut** ;
- choisir un **filtre solaire** (lumière visible, Hydrogène Alpha, Corona Hole, Magnétosphère) sur l'onglet Soleil.

Le dépôt GitHub : [Creations-Daniel-Dube/dubplanetar](https://github.com/Creations-Daniel-Dube/dubplanetar)

---

## Manuel de l'utilisateur (français)

### Démarrage

Lancez le programme **dubPlanetar**. Une fenêtre s'ouvre : menu à gauche, ciel et vue à droite. Au premier démarrage, la vue **Système Solaire** est affichée avec la date et l'heure actuelles (arrondies à la minute).

### Menu (colonne de gauche)

Quatre entrées mènent aux parties du logiciel :

| Bouton | Rôle |
|--------|------|
| **Système Solaire** | Carte 3D du Système solaire (Soleil, planètes et comètes). |
| **Planètes à l'échelle** | Mercure à Neptune sur une même échelle en secondes d'arc. |
| **Lune** | La Lune seule, en grand sur tout l'écran. |
| **Soleil** | Le Soleil maintenant, à l'heure de l'ordinateur. |

La **date**, l'**heure** et l'**animation** se règlent dans le bandeau en bas des écrans **Système Solaire**, **Planètes à l'échelle** et **Lune** (pas d'onglet dédié). L'onglet **Éphémérides** reprend la même horloge pour sa fenêtre de 365 jours.

### Vision réelle des objets

Case en haut de chaque écran, et dans les fenêtres de détail / satellites. Décochée par défaut : les disques restent éclairés pour montrer le détail (phase, cartes, relief).

Cochée, la luminosité suit la magnitude visuelle, dans l'esprit d'un télescope de 305 mm d'ouverture. Mercure et Vénus deviennent un reflet éblouissant : disque blanc, halo large, limbe fondu dans le ciel. Mars reste rosée, et ses zones sombres restent lisibles. Jupiter, Saturne et la Lune sont très lumineux, mais les bandes et les mers ne disparaissent pas. Uranus est un disque vert pâle, Neptune un disque bleu plus sombre. Le trait bleu de l'axe du pôle disparaît s'il est affiché : ce n'est pas de la lumière.

Le fond juste derrière chaque disque imite le ciel terrestre à 45° N, avec la longitude du fuseau horaire de l'ordinateur. Loin du Soleil, la nuit, il est presque noir (Saturne à l'opposition). Près du Soleil, ou en plein jour, il devient clair (Mercure au crépuscule, Lune de jour). Depuis une autre planète, ce ciel ne s'applique pas : la Lune, elle, reste vue de la Terre.

Sur l'onglet **Soleil**, la Vision réelle montre un disque aveuglant dans un **ciel paysage** (~55°) avec bande d'horizon, le Soleil à ~15° au-dessus du sol. Depuis la **Terre** ou **Mars**, le ciel prend une teinte diurne et un halo atmosphérique. Depuis les autres planètes, le fond reste sombre.

### Date, heure et animation

Le bandeau bas est l'**horloge commune** des vues **Système Solaire**, **Planètes à l'échelle** et **Lune**. Tout ce que vous réglez ici s'applique en même temps à ces trois vues, et sert aussi de point de départ aux tables de l'onglet **Éphémérides** (fenêtre de 365 jours). L'onglet **Soleil** ne la suit pas : il reste à la date et à l'heure actuelles de l'ordinateur.

**À droite — Date**

- Titre **Date**, puis **Heure** (0–23) et **Minute** (0–59).
- **Maintenant** : revient à la date et à l'heure locales du moment (minute tronquée).
- La ligne verte rappelle l'instant en **heure locale** et l'équivalent **UTC**.
- **Double-cliquez** cette ligne pour ouvrir un calendrier (mois français, grille lu…di) et changer le jour, le mois ou l'année (1000–2500). Les jours invalides sont ajustés automatiquement.

**À gauche — Animation**

- **Lecture** avance, **Reculer** recule, **Arrêt** fige l'instant dès le premier clic. Le sens en cours est en vert. Le premier pas part tout de suite, puis un pas toutes les 0,7 s, une fois l'image affichée.
- **1 fois** avance d'un seul saut, puis s'arrête. Un clic, un pas.
- Pendant la préparation, **Génération en cours...** s'affiche au centre. L'image précédente reste visible, et Arrêt, le menu et la date restent utilisables.
- **Saut** : un nombre et une unité. Jours de 1 à 365, mois de 1 à 12, années de 1 à 10.
- L'heure et la minute ne changent pas pendant l'animation. Un 31 ramené dans un mois plus court tombe sur le dernier jour de ce mois.
- La lecture s'arrête à l'an 1000 et à l'an 2500.
- L'onglet **Soleil** n'a pas de bandeau. Changer d'onglet n'arrête pas la lecture.

### Système Solaire

Vue **3D** du Système solaire à l'instant choisi : Soleil lumineux au centre, planètes texturées éclairées, comètes (noyau + queues), étiquettes en français.

**Comètes**

Au démarrage, un fil d'arrière-plan charge le catalogue MPC **AllCometEls.txt** (cache `%LOCALAPPDATA%/dubPlanetar/`, rafraîchi s'il a plus de 7 jours). Sur **Système Solaire**, seules les comètes avec périhélie dans la fenêtre **[−3 mois, +12 mois]** autour de la date affichée (ou encore proches du Soleil, `r ≤ 8 UA`), hors fragments **SOHO**, sont dessinées, filtrées aussi par le curseur de magnitude et la case des périodiques. Un bandeau jaune **Traitement des comètes en cours...** apparaît tant que le catalogue n'est pas prêt. **Clic** sur une comète : fenêtre de détail (éléments orbitaux, distance, rendu agrandi).

En haut au centre : **recherche de comète** (catalogue hors SOHO, périhélie entre les années **−100** et **2500** — plage du calendrier). Tapez un nom ou une désignation, triez par **Nom** ou par **Périhélie** (récent → ancien), puis choisissez une entrée dans la liste : la date et l'heure du bandeau passent au jour du périhélie (l'animation s'arrête) et la vue se centre sur la comète (fenêtre de détail). La comète choisie reste dessinée même hors du filtre carte habituel ; les cases d'affichage et le curseur de magnitude sont ajustés pour qu'elle soit visible.

**Commandes**

- **Molette** : zoom.
- **Bouton droit** + glisser : rotation (yaw / pitch).
- **Bouton gauche** + glisser : pan.
- **Clic** (sans glisser) sur une planète : ouvre une fenêtre **« {planète} vue depuis la Terre »** (phase, carte, anneaux le cas échéant, cases Vision réelle / Nord / Axe du pôle). Échap ferme la fenêtre.
- **Clic** sur une comète : ouvre sa fenêtre de détail.
- Case **Afficher les orbites** (cochée par défaut).
- Case **Afficher les comètes** (cochée par défaut).
- Recherche **Comète** : filtre + tri Nom / Périhélie → périhélie + focus sur la comète.
- Curseur **Luminosité Soleil** (réglage du halo).
- **Grossissement par défaut** : revient au cadrage, pan et orientation d'ouverture (vue polaire écliptique).
- Barre d'échelle en UA.

Cette vue suit la date et l'animation du bandeau.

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

- Phase réaliste : côté nuit noir, côté jour éclairé par le Soleil (modèle de type « Lambert »).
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

Le champ de départ contient l'orbite la plus large : les lunes sont alors des points, classés par magnitude. La molette zoome sans changer les écarts ni les diamètres. Dès qu'un satellite fait au moins trois pixels (surtout les lunes de Jupiter, et Titan), il devient un petit disque avec sa phase. Une lune derrière la planète, ou dans son ombre, disparaît. Sur Jupiter et Saturne, l'ombre de la lune est dessinée sur le disque quand elle tombe du côté visible. Au-delà de la magnitude 16, le point n'est plus tracé.

La fenêtre suit la date et l'animation. Elle reprend les cases **Vision réelle des objets**, **Nord vers le bas** et **Axe du pôle**. La croix ou Échap ferment la fenêtre. Changer **Vu depuis** la ferme aussi.

### Lune

Même date et heure que les planètes, mais **un seul disque**, aussi grand que le cadre le permet. Une Lune de **35′** le remplit ; plus elle est loin, plus le disque rétrécit (super-Lune près du périgée, plus petite à l’apogée).

**En-tête** : titre, date, cases **Nord vers le bas** et **Axe du pôle**.

**Sous le disque** : nom, diamètre en **minutes d'arc** (′), pourcentage éclairé.

**Grossissement** : la molette, ou le pavé tactile, le pointeur sur l'image, agrandit le disque jusqu'à **huit fois** la taille d'ouverture. On ne peut pas le rendre plus petit que cette taille (une Lune de 35′ qui remplit le cadre, ou plus petite si elle est loin). **Glisser** déplace l'image dans le cadre. Le bouton **Grossissement par défaut**, à droite, revient à cette taille et recentre ; il est inactif quand on y est déjà. Le grossissement reste si vous changez d'onglet. En Vision réelle, le zoom reste stable (plus de « coches » / sauts).

**Relief (optionnel)** : si une carte de hauteur `moon_bump` est présente (voir ci-dessous), les crêtes et pentes sont un peu plus claires ou plus sombres selon l'angle du Soleil — surtout près du **terminateur**. Ce n'est pas une simulation d'ombres portées au fond des cratères.

**Survol** : distance en kilomètres, diamètre en minutes d'arc, % éclairé, phase, latitude sous-terrestre.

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

La molette **rétrécit le champ** (55° / zoom) et grossit le Soleil dans le paysage, sans dépasser **trente-deux fois**. Le zoom est **ancré sur le Soleil** : sa position à l'écran reste celle de l'ouverture ; c'est l'horizon qui descend quand on grossit (il ne sort plus du cadre). **Glisser** déplace le paysage. Depuis la Terre ou Mars, ciel diurne teinté et halo atmosphérique.

La liste **Vu depuis** est la même que dans **Planètes à l'échelle** (disponible en lumière visible).

**Grossissement** : même geste que pour la Lune, et le même bouton **Grossissement par défaut** (zoom + pan). Hors Vision réelle, la taille d'ouverture est celle du paragraphe Mercure. La photo SDO n'est utilisée que hors Vision réelle : le zoom l'agrandit, il n'en fabrique pas une plus fine.

**En-tête** : titre, heure de l'ordinateur, origine de l'image, case **Nord vers le bas** (rotation de 180°, les textes restent lisibles). Le sous-titre rappelle : molette pour zoomer, glisser pour déplacer.

**Sous le disque** : nom, diamètre en **minutes d'arc** (′), distance en unités astronomiques ; en Vision réelle, la magnitude visuelle aussi.

Si le réseau manque, la dernière image enregistrée est réaffichée. Sans aucune image en réserve, un disque uni de secours prend la place, à la même échelle.

### Images optionnelles

Le logiciel **n'inclut pas** de photos NASA dans le dépôt. Vous pouvez enrichir l'affichage en plaçant des fichiers image dans le dossier **`assets/textures`** à côté du programme (ou du dossier de travail habituel).

| Fichier | Corps |
|---------|--------|
| `mercury.png`, `venus.png`, `mars.png` | Planètes |
| `jupiter.png`, `saturn.png`, `uranus.png`, `neptune.png` | Planètes |
| `earth.png` | Terre (même cadrage que les autres planètes) |
| `moon.png` | Lune (carte équatoriale, nord en haut) |
| `mercury_horizon.png` … `neptune_horizon.png`, `earth_horizon.png` | Bande sol / horizon (Vision réelle Soleil) |

Formats acceptés : **PNG** ou **JPEG**. Les planètes utilisent la longitude 0° **à gauche** de l'image ; la Lune place la longitude 0° **au centre** (face principale au milieu).

**Horizon Soleil (optionnel)** : image de **sol seulement**, le **haut** de l'image = ligne d'horizon (pas de ciel dans le fichier). Utilisée uniquement en Vision réelle sur l'onglet Soleil ; sans fichier, une teinte dérivée de l'albédo de la planète remplace la bande.

**Relief lunaire (optionnel)** : `moon_bump.png` (ou `.jpg`), en **niveaux de gris**, **plus clair = plus haut**, même cadrage que `moon.png`. Sans ce fichier, la Lune reste lisse à part le terminateur.

Après avoir ajouté ou remplacé une image, **changez de minute ou cliquez dans la vue** pour forcer un nouvel affichage.

### Limites connues

- Un seul instant à la fois (pas de comparaison entre plusieurs dates).
- Les comètes viennent du catalogue MPC courant (éléments képlériens deux-corps, sans forces non-gravitationnelles). Pas d'astéroïdes. Les satellites montrés sont les plus lumineux de chaque planète ; Neptune n'affiche que Triton.
- Leur place est celle d'un atlas amateur (environ une minute d'arc), pas une éphéméride de sonde.
- Les photos des planètes et de la Lune sont des cartes fixes, sans météo. Sur Jupiter, la Grande Tache rouge suit sa longitude Système II (service JGRS de l'IMCCE) ; le reste de la photo ne change pas. Sans réseau, la dernière longitude enregistrée sert, sinon une dérive de secours.
- L'image du Soleil est le dernier cliché du filtre choisi disponible au moment du téléchargement (souvent différé de quelques minutes), pas une reconstitution pour une date passée. Depuis une autre planète, cette photo ne tourne pas pour montrer l'hémisphère solaire qui lui fait face.
- L'éclairage du relief lunaire accentue les pentes ; il ne calcule pas les ombres profondes dans les cratères.
- Le grossissement de la Lune et du Soleil ne descend pas sous la taille d'ouverture. Très poussé, il adoucit l'image : il n'ajoute pas de détails absents de la carte lunaire ou de la photo SDO.
- Calculs pensés pour les usages amateurs (années 1000–2500) ; ce n'est pas un outil professionnel de mission spatiale.

### Aide rapide

1. Ouvrez **Système Solaire** pour la carte 3D ; cliquez une planète pour son détail depuis la Terre.
2. Réglez la **Date** / **Heure** dans le bandeau (ou **Maintenant**), ou double-cliquez pour le calendrier.
3. Ouvrez **Planètes à l'échelle** pour comparer les tailles et phases.
4. Ouvrez **Lune** pour le détail lunaire.
5. Ouvrez **Soleil** pour le disque du moment ; choisissez un **Filtre** si besoin.
6. Cochez ou décochez **Nord vers le bas** et **Axe du pôle** selon votre habitude.
7. Cochez **Vision réelle des objets** pour une luminosité et un ciel proches de l'oculaire.
8. Dans **Animation**, choisissez le saut, puis **Lecture**, **Reculer** ou **1 fois**.
9. Sur **Lune** ou **Soleil**, la molette grossit et le glisser déplace. **Grossissement par défaut** retrouve la taille d'ouverture.
10. Dans **Planètes à l'échelle**, choisissez **Vu depuis**, ou double-cliquez une planète pour ses satellites.

---

## User manual (English)

### Getting started

Open **dubPlanetar**. The window has a left-hand menu and a main sky view. On first launch, the **Système Solaire** (*Solar System*) tab is shown with the current local date and time (rounded to the minute).

You can browse the **Solar System** in 3D, view the planets and the Sun **from another planet** (the Moon stays as seen from Earth), open a planet's **moons** with a double-click when the view is from Earth, **magnify** and pan the Moon or the Sun with the scroll wheel and drag, and pick a **solar filter** on the Soleil tab. **Grossissement par défaut** restores the opening framing.

### Left menu

| Button | Purpose |
|--------|---------|
| **Système Solaire** | 3D map of the Solar System (Sun, planets, and comets). |
| **Planètes à l'échelle** | Mercury through Neptune on one arcsecond scale. |
| **Lune** | The Moon alone, large on screen. |
| **Soleil** | The Sun right now, on the computer's clock. |

**Date**, **time**, and **animation** live in the bottom bar on **Système Solaire**, **Planètes à l'échelle**, and **Lune** (there is no separate date tab).

### Real view of objects

Checkbox at the top of every screen, and in the detail / satellite windows. Unchecked by default: disks stay exposed so phase, maps, and relief remain visible.

Checked, brightness follows visual magnitude, in the spirit of a 305 mm telescope. Venus becomes an almost white disk with a glow. Uranus and Neptune stay visible, dimmer, and keep their color. The blue pole axis is hidden when shown: it is not light.

The patch behind each disk imitates the terrestrial sky at 45° N, using the longitude of the computer's time zone. Far from the Sun at night it is nearly black (Saturn at opposition). Close to the Sun, or in daytime, it turns bright (Mercury in twilight, the Moon by day). From another planet that sky is not applied; the Moon stays as seen from Earth.

On the **Soleil** tab, Vision réelle shows a blinding disk in a **landscape sky** (~55°) with a horizon strip, the Sun about 15° above the ground. From **Earth** or **Mars**, the sky takes a daytime tint and an atmospheric haze. From other planets the background stays dark.

### Date, time, and animation

The bottom bar is the **shared clock** for **Système Solaire**, **Planètes à l'échelle**, and **Lune**. Whatever you set here applies at once to those three views, and is also the start of the **Éphémérides** 365-day tables. The **Soleil** tab ignores it and stays on the computer's current date and time.

**Right — Date**

- Section **Date**, then **Heure** (0–23) and **Minute** (0–59).
- **Maintenant** (*Now*): reset to current local time (minute truncated).
- The green line shows **local time** and **UTC**.
- **Double-click** that line to open a calendar (French months, Mon…Sun grid) and change day, month, or year (1000–2500). Invalid dates are clamped automatically.

**Left — Animation**

- **Lecture** plays forward, **Reculer** plays backward, **Arrêt** stops on the first click. The active direction is green. The first step is immediate, then one step every 0.7 s once the picture is on screen.
- **1 fois** moves forward by a single step, then stops. One click, one step.
- While a picture is prepared, **Génération en cours...** appears in the center. The previous picture stays up, and Stop, the menu, and the date stay usable.
- **Saut**: a count and a unit. Days 1–365, months 1–12, years 1–10.
- Hour and minute stay put during animation. A day that does not exist in the target month lands on the last day of that month.
- Playback stops at year 1000 and year 2500.
- **Soleil** has no bar. Switching tabs does not stop playback.

### Solar System

**3D** view of the Solar System at the chosen instant: bright Sun at the centre, lit textured planets, luminous comets, French labels.

**Comets**

At launch a background thread loads the MPC **AllCometEls.txt** catalog (cached under `%LOCALAPPDATA%/dubPlanetar/`, refreshed if older than 7 days). On **Système Solaire**, only comets with perihelion in **[−3 months, +12 months]** around the displayed date (or still near the Sun, `r ≤ 8 AU`), excluding **SOHO** fragments, are drawn — also filtered by the magnitude slider and the periodic checkbox. A yellow banner **Traitement des comètes en cours...** shows while the catalog loads. **Click** a comet for its detail window.

**Controls**

- **Scroll wheel**: zoom.
- **Right-drag**: rotate (yaw / pitch).
- **Left-drag**: pan.
- **Click** (no drag) on a planet: opens **« {planet} vue depuis la Terre »** (phase, map, rings when applicable, Real vision / North / Pole-axis checkboxes). Escape closes it.
- **Click** a comet: opens its detail window.
- **Afficher les orbites** (on by default).
- **Afficher les comètes** (on by default).
- **Luminosité Soleil** slider (halo brightness).
- **Grossissement par défaut**: restores opening zoom, pan, and orientation (top-down ecliptic).
- Scale bar in AU.

This view follows the shared date and animation bar.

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

- Realistic terminator: night side black, day side sunlit.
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

The opening field contains the widest orbit, so the moons are points ranked by magnitude. The scroll wheel zooms without changing separations or diameters. Once a moon is at least three pixels across (mainly Jupiter's moons, and Titan), it is drawn as a small disk with its phase. A moon behind the planet, or in its shadow, disappears. On Jupiter and Saturn the moon's shadow is drawn on the disk when it falls on the visible face. Fainter than magnitude 16, the point is not drawn.

The window follows the date and the animation. It uses **Vision réelle des objets**, **Nord vers le bas**, and **Axe du pôle**. The close box or Escape dismisses it. Changing **Vu depuis** closes it too.

### Moon

Same date and time as the planets, with a **single disk** as large as the frame allows. A Moon of **35′** fills it; a more distant Moon is drawn smaller (a supermoon near perigee, a smaller one at apogee).

**Header**: title, date, **Nord vers le bas** and **Axe du pôle** checkboxes.

**Labels**: name, diameter in **arcminutes** (′), illuminated %.

**Magnification**: with the pointer over the picture, the scroll wheel or trackpad enlarges the disk up to **eight times** the opening size. It cannot be drawn smaller than that size. **Drag** pans within the frame. **Grossissement par défaut** returns to that size and recenters; it is inactive when you are already there. The magnification is kept if you switch tabs. In Vision réelle, zoom stays stable (no stuttering jumps).

**Optional relief**: with a grayscale height map `moon_bump` (see below), slopes catch sunlight near the **terminator** more strongly. This is slope shading, not ray-traced crater shadows.

**Hover**: distance (km), diameter (′), illuminated %, phase, sub-Earth latitude.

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

The wheel **narrows the field** (55° / zoom) and enlarges the Sun in the landscape, up to **thirty-two times**. Zoom is **anchored on the Sun**: its screen position stays the opening one; the horizon drops as you magnify (the Sun no longer leaves the frame). **Drag** pans the landscape. From Earth or Mars: daytime tinted sky and atmospheric haze.

The **Vu depuis** list is the same one as on **Planètes à l'échelle** (available in visible light).

**Magnification**: the same gesture as on the Moon, and the same **Grossissement par défaut** button (zoom + pan). Outside Vision réelle, the opening size is the Mercury-fills-frame scale above. The SDO photo is used only outside Vision réelle: zoom makes it larger, it does not invent a sharper one.

**Header**: title, computer time, image source, and the **Nord vers le bas** checkbox (a 180° turn; labels stay upright). The subtitle reminds you: use the wheel to zoom, drag to pan.

**Under the disk**: name, diameter in **arcminutes** (′), distance in astronomical units; in Vision réelle, visual magnitude as well.

If the network is down, the last saved image is shown again. With no saved image, a plain fallback disk is drawn at the same scale.

### Optional images

The app **does not ship** planetary photo maps. Place files in **`assets/textures`** next to the program (or your usual working folder).

| File | Body |
|------|------|
| `mercury.png` … `neptune.png` | Planets |
| `earth.png` | Earth (same framing as the other planets) |
| `moon.png` | Moon (equirectangular, north up) |
| `mercury_horizon.png` … `neptune_horizon.png`, `earth_horizon.png` | Ground / horizon strip (Sun Vision réelle) |

**PNG** or **JPEG**. Planets: longitude 0° at the **left** edge of the map. Moon: longitude 0° at the **center** (near side centered).

**Optional Sun horizon**: **ground only**, **top of the image** = horizon line (no sky in the file). Used only with Vision réelle on the Soleil tab; without a file, a tint from the planet albedo fills the band.

**Optional Moon relief**: `moon_bump.png` or `.jpg`, grayscale, **brighter = higher**, same framing as `moon.png`. Without it, the Moon uses smooth lighting only.

After adding or changing a file, **change the time by one minute or click the view** to refresh.

### Known limits

- One instant at a time (no multi-date comparison).
- Comets use the current MPC catalog (two-body Kepler elements; no non-gravitational forces). No asteroids. The moons shown are the brightest of each planet; Neptune shows only Triton.
- Their places are amateur-atlas accuracy (about one arcminute), not a spacecraft ephemeris.
- Planet and Moon textures are static, with no weather. On Jupiter the Great Red Spot follows its System II longitude (IMCCE JGRS service); the rest of the photo does not change. Offline, the last saved longitude is used, or a fallback drift.
- The Sun picture is the latest frame for the chosen filter at download time (often a few minutes behind), not a reconstruction for a past date. From another planet, that photo does not rotate to the solar hemisphere facing that planet.
- Lunar bump shading exaggerates slopes; it does not model deep crater shadowing.
- Moon and Sun magnification cannot go below the opening size. Pushed far, it softens the picture: it does not add detail that is not in the lunar map or the SDO photo.
- Suited to amateur use (years 1000–2500), not professional mission planning.

### Quick workflow

1. Open **Système Solaire** for the 3D map; click a planet for its Earth-based detail.
2. Set **Date** / **Heure** in the bottom bar (or **Maintenant**), or double-click for the calendar.
3. Open **Planètes à l'échelle** to compare sizes and phases.
4. Open **Lune** for the Moon.
5. Open **Soleil** for the Sun as it is now; pick a **Filtre** if you like.
6. Toggle **Nord vers le bas** and **Axe du pôle** to match your habit.
7. Check **Vision réelle des objets** for eyepiece-like brightness and sky.
8. In **Animation**, set the step, then press **Lecture**, **Reculer**, or **1 fois**.
9. On **Lune** or **Soleil**, the wheel magnifies and drag pans. **Grossissement par défaut** restores the opening size.
10. On **Planètes à l'échelle**, choose **Vu depuis**, or double-click a planet for its moons.

---

## Licence

Voir le dépôt pour les conditions de distribution. Les cartes d'images que vous ajoutez localement restent sous **votre** responsabilité (droits d'auteur et sources).

Le fond d'étoiles des vues SIM (satellites, conjonction / occultation, éclipse solaire) utilise un extrait (magnitude ≤ 8) de la base **HYG** (Hipparcos / Yale / Gliese), © David Nash / Astronomy Nexus, licence [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/).

*Creations-Daniel-Dube*
