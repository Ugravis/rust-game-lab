# Architecture

Statut : **brouillon à valider**. Squelette technique du jeu, posé avant de développer les fonctionnalités une par une. Rien n'est encore implémenté, sauf ce qui est marqué ✅. Les décisions ouvertes sont regroupées au §11 (**D1…D8**).

Documents liés :
- [vision-fonctionnelle.md](vision-fonctionnelle.md) : ce que le jeu doit permettre.
- [vehicules/familles.md](vehicules/familles.md) : familles et options de véhicules.
- [vehicules/liaisons.md](vehicules/liaisons.md) : attelages, treuil, barre, arrimage.
- [vehicules/definition.md](vehicules/definition.md) : ce qui définit un véhicule et comment le simuler.

## 1. Objectifs

- **60 fps stables minimum sur desktop.** Chaque système annonce son coût par image et comment il évolue (nombre de véhicules, de contacts, de chunks).
- **Simulation lourde** : machines, hydraulique, pression au sol, terrain déformable à terme.
- **Briques réutilisables** : chaque domaine est un crate qui expose un `Plugin` Bevy. Les calculs purs vivent dans des crates sans ECS, testables seuls.
- **Contenu en données** : véhicules, remorques et équipements sont des assets (RON + glTF), pas du code.
- **Fonctionnalité par fonctionnalité** : ce document fixe le squelette ; chaque fonctionnalité est ensuite conçue puis construite à son tour.

## 2. Principes

1. **Simulation et présentation séparées.** La simulation tourne en `FixedUpdate` au rythme de la physique. Le rendu, le HUD et la caméra tournent en `Update` et ne font que lire.
2. **Cœur pur, enveloppe ECS fine.** Les formules (pneu, suspension, boîte, hydraulique, sol) sont des types Rust simples, sous la forme `step(&mut self, entrées, dt) -> sorties`. Les systèmes ECS rassemblent les entrées, appellent le cœur et écrivent les résultats.
3. **Composition plutôt que familles codées en dur.** Un véhicule est une entité avec des composants (train roulant, transmission, treuil, benne…). Une nouvelle famille est une nouvelle combinaison.
4. **Aucun état global mutable.** Tout ce qui est propre à un exemplaire est un composant de son entité. Les liens entre entités sont des relations Bevy.
5. **Un seul moteur physique, derrière une frontière étroite.** Avian fournit les corps, les collisions et les articulations. Le contact pneu/sol passe par notre propre requête de sol, pour que le pneu ne dépende pas des particularités du moteur et que le terrain puisse se déformer.
6. **Modes explicites.** Les modes de jeu sont des `States` Bevy, et les contextes d'entrée en découlent.
7. **Tout réglable en dev.** Chaque valeur qui façonne un comportement est un champ `Reflect`, d'une ressource réglable ou de l'asset auquel elle appartient (✅ `tunables`).
8. **Valeurs déterminées ici.** Aucune valeur n'est reprise d'ailleurs : elles sont établies au fil du développement, à partir de données réelles et de mesures sur banc d'essai.

## 3. Organisation du workspace

Un crate est créé quand la première fonctionnalité en a besoin, pas avant. Graphe cible, des feuilles vers le binaire :

```
foundation   unités, maths, repère châssis, couches de collision, API des réglages
dynamics     SANS ECS. pneu, suspension, roue, chenille, organes de transmission, géométrie de direction
hydraulics   SANS ECS. pompe, distributeur, vérin, moteur hydraulique, partage de débit
terramech    SANS ECS. matériaux de sol, pression ↔ enfoncement, cisaillement
terrain      chunks de grille de hauteurs, génération, matériaux, requête de sol, déformation
vehicle      ECS : création depuis une définition, contacts, train roulant, transmission
coupling     ECS : ancrages, attelages, barre, treuil, arrimage (une seule notion de liaison)
mechanism    ECS : ensembles actionnés (benne, tourelle, articulation, bras, lame)
actor        ECS : personnage à pied, montée et descente des véhicules
interaction  ECS : éléments interactifs et propositions d'action, unifiés
input        actions et contextes par mode
camera       poursuite, cockpit, vue d'ensemble, vol libre
hud          interface de jeu
content      chargement des définitions et conventions glTF
world        cartes, terrain d'essai, cycle jour/nuit
devtools     panneau de réglages, overlays, inspecteurs (feature `dev`)
game         binaire : fenêtre, assemblage des plugins, états
```

Règles :
- Les crates `dynamics`, `hydraulics` et `terramech` ne dépendent que de `foundation` et `glam` : ni ECS Bevy, ni Avian.
- Pas de dépendance circulaire. `coupling` et `mechanism` dépendent de `vehicle`, jamais l'inverse : `vehicle` expose des composants et des ensembles de systèmes sur lesquels ils se branchent.
- La présentation n'écrit jamais dans un composant de simulation.

Existant ✅ :
- crate `game` : `terrain`, `camera` (libre, vue d'ensemble, joueur), `tunables` + `debug`, `maps`, `environment`, `sandbox` ;
- crate `dynamics` (sans ECS) : pneu, ressort, rotation de roue, suspensions indépendante et à essieu rigide, transmission de base (moteur avec inertie, convertisseur avec embrayage de démarrage et de pontage, boîte automatique, différentiels ouverts), direction d'Ackermann, train roulant en sous-pas ; bancs d'essai sans affichage ;
- crate `tunables_meta` : métadonnées des réglages du panneau de debug (groupes de champs), pour que tout crate puisse déclarer des réglages sans dépendre de `game` ;
- crate `vehicle` : définitions RON avec héritage et composants partagés (moteurs, transmissions, roues : fichiers référencés, surchargeables), création, requête de sol par rayon, simulation, télémétrie, commandes, affichage mécanique, panneaux HUD du véhicule ;
- crate `hud` (`bevy_ui`) : emplacements à l'écran (barre du bas, colonne latérale défilable), panneaux repliables, thème, polices, zoom `Shift +` / `Shift -` ; les autres crates y enregistrent leurs panneaux.

Les autres crates seront créés à leur premier besoin (**D7**).

## 4. Ordonnancement d'un pas

Physique Avian à pas fixe. Les calculs raides des véhicules tournent en sous-pas à l'intérieur d'un pas.

`FixedUpdate`, dans cet ordre :
1. **Commandes** : joueur ou IA vers les commandes du véhicule et des équipements. Un véhicule remorqué tire ses commandes de sa liaison.
2. **Contacts** : une requête de sol par point de contact.
3. **Véhicule en sous-pas** : transmission, hydraulique, pneus, masses non suspendues, terramécanique. Le résultat est une somme d'efforts sur les corps.
4. **Liaisons** : efforts des câbles, état des attelages, ruptures.
5. **Mécanismes** : efforts des actionneurs sur les articulations.
6. Pas Avian.
7. **Après le pas** : télémétrie, dommages issus des chocs, carburant, mise en veille.

`Update` : rendu (roues, suspensions, câbles, vérins), caméra, HUD, invites d'interaction.

Veille : un véhicule à l'arrêt, sans commande ni liaison active et sur un support immobile, s'endort et sort des étapes 2 à 5.

## 5. Véhicules

Voir [vehicules/definition.md](vehicules/definition.md) pour ce qu'un véhicule déclare et comment sa physique est simulée. Choix d'architecture correspondants :
- La définition est un asset avec héritage. La création construit un arbre d'entités : corps, points de contact, équipements.
- Le train roulant est générique. Les **points de contact** (roue ou galet), les **suspensions** (indépendante, essieu rigide, balancier, aucune) et la **propulsion** (roue avec pneu, chenille) sont des briques combinables.
- Les masses non suspendues, la rotation des roues, la transmission et l'hydraulique sont intégrées par notre code en sous-pas ; seule la somme des efforts va au moteur physique.
- Les modifications d'un exemplaire (aménagement, chargement, peinture) changent ses composants, jamais la définition du modèle.
- La vue mécanique est un mode de rendu, disponible pour tout véhicule.

## 6. Terrain et sol

- **Grille de hauteurs régulière en chunks**, avec un collider heightfield ✅.
- **Couches par chunk** : hauteur et matériau ; plus tard compaction et humidité.
- **Requête de sol** : un seul point d'entrée pour tous les contacts. Elle répond analytiquement pour le terrain, par lancer de forme Avian pour le reste, et renvoie point, normale, matériau, corps et vitesse du support.
- **Déformation** (plus tard) : écriture dans les couches, reconstruction progressive du mesh et du collider des chunks touchés, dans un budget par image.
- Les stations du terrain d'essai sont des tampons de hauteur et de matériau appliqués à une carte.

## 7. Liaisons

Voir [vehicules/liaisons.md](vehicules/liaisons.md).
- Un composant **ancrage** sur une entité enfant (véhicule, remorque, décor) : type, repère local, ce qu'il accepte, occupation. Les ancrages sont placés dans le modèle 3D (objets vides nommés).
- Une entité **liaison** relie deux ancrages ; son type détermine sa physique : articulation Avian (attelages, barre), élément de force (câble de treuil), solidarisation (arrimage, **D4**).
- Un seul système calcule les propositions (portée, vitesse, compatibilité, occupation).

## 8. Hydraulique et mécanismes

- **Circuit** (crate `hydraulics`) : prise de force → pompe → distributeurs → organes (vérins, moteurs). Partage du débit, pression selon la charge, puissance prélevée sur le moteur.
- **Mécanisme** (crate `mechanism`) : une articulation entre deux pièces avec un actionneur. Benne, tourelle, articulation de châssis, bras et lame l'utilisent tous.
- La transmission hydrostatique utilise le même circuit.
- Une première version peut piloter en débit seul, derrière les mêmes interfaces ; la pression viendra ensuite sans toucher aux mécanismes.

## 9. Joueur, modes, entrées, interaction

- **États** : `Loading` → `InGame` (sous-états `Playing`, `Paused`, `Garage`). Mode de contrôle calculé : à pied, au volant (de quelle entité), vol libre, vue d'ensemble.
- **Entrées** : un contexte d'actions par mode (conduite, à pied, vol, visée du treuil, menus). La pause empile un contexte au lieu de couper les entrées.
- **Interaction** : un seul composant « interactif » (type, zone d'atteinte, invite, appui court ou maintenu) et un seul système de sélection pour tous les acteurs : pompe, garage, site de chargement, portes, sièges, attelages, ancrages.
- **À pied** : contrôleur de personnage cinématique (lancers de forme Avian), utilisable aussi à l'intérieur d'un véhicule en mouvement.

## 10. Présentation, assets, sauvegarde, tests

- **Caméras** : un seul rig actif, choisi par le mode de contrôle (✅ libre et vue d'ensemble).
- **HUD** : `bevy_ui`. Chaque crate enregistre ses panneaux.
- **Outils** : egui ✅.
- **Assets** : Blender reste la source. Repère : x à droite, y en haut, −z vers l'avant, comme Bevy. Le glTF porte enveloppes de collision, ancrages, roues, charnières de portes, feux et sièges sous forme d'objets nommés ; on peut y attacher des composants depuis Blender (Skein). Peinture par réécriture d'une texture palette propre à chaque exemplaire.
- **Sauvegarde** : sérialisation des composants de jeu de chaque exemplaire.
- **Tests** : unitaires sur les crates purs ; bancs d'essai sans affichage (Bevy minimal + Avian) ; stations du terrain d'essai pour le ressenti.
- **Budget** : au moins 20 véhicules actifs ; par véhicule et par pas, une requête de sol par contact et des sous-pas en calcul pur ; profilage avec la feature `fps` et Tracy.

## 11. Décisions ouvertes

| # | Décision | Recommandation | Quand |
|---|---|---|---|
| D1 | Modèle de pneu : glissement à brosse ou formule empirique simplifiée | **Décidé** : courbe à brosse appliquée à la déflexion de l'empreinte (relaxation), ce qui tient le véhicule à l'arrêt sans cas particulier | ✅ |
| D2 | Essieu rigide : état intégré par notre code, ou corps Avian articulé | **Décidé** : état intégré (débattement + roulis) | ✅ |
| D3 | Articulé : deux corps + articulation, ou un corps à points de contact mobiles | Deux corps (masses voisines, vrais vérins) | Arrivée de la chargeuse |
| D4 | Arrimage : articulation fixe ou suivi cinématique | Articulation fixe d'abord | Arrivée du porte-engins |
| D5 | Pièces mobiles lourdes : corps articulés ou pièces pilotées avec réactions | Prototype avant la pelle | Avant la pelle |
| D6 | Périmètre | **Décidé** : tous les véhicules, routiers compris. Une berline et un 4x4 partagent les mêmes briques, réglées différemment ; aucune famille n'a de code propre | ✅ |
| D7 | Moment du découpage du crate `game` | **Décidé** : au premier besoin réel ; `dynamics` et `vehicle` créés avec les véhicules de test | ✅ |
| D8 | Internationalisation | Plus tard | Quand l'interface grandit |

## 12. Ordre des dépendances (pas une feuille de route)

Ce qui doit exister avant quoi. Les étapes, c'est toi qui les choisis.

1. Terrain avec matériaux, requête de sol, terrain d'essai.
2. Premier véhicule : train roulant, pneu, sous-pas (D1).
3. Transmission et direction.
4. Autres trains roulants : essieu rigide, chenille, articulé (D2, D3).
5. Liaisons : remorques, treuil, barre, arrimage.
6. Hydraulique et mécanismes : hydrostatique, benne, tourelle, puis bras et godet (D5).
7. À pied, interaction, carburant, chargement, dommages.
8. Modèles dessinés, HUD.
9. Plus tard : garage, intérieurs, climat, plans, langues, terrain déformable.
