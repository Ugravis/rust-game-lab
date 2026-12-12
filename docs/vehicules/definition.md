# Qu'est-ce qui définit un véhicule

Statut : **brouillon à valider**. Ce qu'un véhicule doit déclarer, et comment sa physique doit être simulée. Niveau visé : **simulation lourde** (décision du 2026-12-12). Les valeurs numériques ne sont pas fixées ici : elles seront déterminées au fil du développement, à partir de données réelles (fiches techniques) et de mesures sur banc d'essai.

Les familles et options sont dans [familles.md](familles.md), les liaisons dans [liaisons.md](liaisons.md).

## 1. Ce qu'un véhicule déclare

Une définition est une donnée (asset), pas du code. Elle peut hériter d'une autre et n'en surcharger qu'une partie (même mécanique, autre apparence ; même base, autre empattement…). Les organes interchangeables (moteur, transmission, roue) sont des fichiers à part, référencés par chemin : un même moteur sert à plusieurs véhicules, et un véhicule peut en changer ou en surcharger quelques valeurs.

### 1.1 Structure

- **Corps rigides** : le châssis, plus chaque sous-ensemble lourd et mobile (caisse avant d'un articulé, tourelle, benne, flèche, balancier, godet).
- **Articulations internes** entre ces corps : axe, butées, actionneur éventuel.
- **Masse et inertie** de chaque corps. Le centre de gravité global est **calculé** (corps, chargement, carburant, occupants), jamais saisi à la main.
- **Volumes de collision** : enveloppes convexes issues du modèle 3D.

### 1.2 Train roulant

- **Roue** : rayon, largeur, masse, inertie en rotation, jante.
- **Pneu** : raideur verticale (fonction de la pression), amortissement de la carcasse, courbe d'adhérence, rayon sous charge, largeur et longueur d'empreinte.
- **Suspension** : son type, sa géométrie (axe de débattement, course, butées, hauteur du centre de roulis) et sa loi effort/déplacement (ressort, amortisseur progressif, barre antiroulis). Types :
  - indépendante, par roue ;
  - essieu rigide (un corps qui porte deux roues, libre en débattement et en roulis), sur ressorts hélicoïdaux (guidé par des bras et une barre Panhard) ou sur ressorts à lames (les lames portent et guident l'essieu ; frottement entre lames) ;
  - balancier / tandem (deux essieux reliés par un pivot) ;
  - aucune (seule l'élasticité du pneu travaille, comme sur une chargeuse).
- **Chenille** : barbotin, roue de tension, galets porteurs (suspension par galet, par bogie ou châssis rigide), patins (largeur, crampons), longueur portante, tension.
- **Géométrie** : empattement, voie, essieux (position, directeur, moteur).

### 1.3 Chaîne de traction

- **Moteur** : courbe de couple, régime de ralenti et maximum, inertie, consommation, frein moteur.
- **Accouplement** : embrayage ou convertisseur de couple.
- **Boîte** : rapports, logique de passage (manuelle ou automatique).
- **Boîte de transfert** : gamme courte, transmission intégrale enclenchable ou permanente, différentiel central.
- **Différentiels** : ouvert, blocable, autobloquant, par essieu.
- **Freins** : de service, de parking, ralentisseur.
- **Prise de force** vers le circuit hydraulique.
- **Variante hydrostatique** : pompe à cylindrée variable et moteurs hydrauliques par chenille ou par roue, à la place des arbres et différentiels.

### 1.4 Direction

- **Roues directrices** : géométrie d'Ackermann autour d'un centre de virage, sur un ou plusieurs essieux ; direction arrière en contre-braquage ou en crabe.
- **Articulation** : vérins entre les deux caisses.
- **Ripage** : différence de vitesse entre gauche et droite (différentiel de direction ou deux moteurs hydrauliques).

### 1.5 Hydraulique

- **Pompe(s)** entraînées par le moteur : cylindrée, pression maximale.
- **Distributeurs** commandés par le conducteur.
- **Organes** : vérins (alésage, tige, course) et moteurs hydrauliques (cylindrée).
- **Partage du débit** entre organes : par priorité ou proportionnel. La puissance prélevée freine le moteur.

### 1.6 Équipements

Treuils, attelages et ancrages, benne, tourelle, bras, lame, stabilisateurs, rampes, soute, réservoirs, éclairage, poste de conduite, intérieur. Chacun est une brique optionnelle qui se greffe sur la structure (voir [familles.md](familles.md) §4).

### 1.7 État propre à chaque exemplaire

Deux exemplaires d'un même modèle ne partagent rien de leur état :
- carburant, dommages, usure ;
- chargement ;
- réglages (pression des pneus) ;
- aménagement, peinture ;
- position et liaisons en cours.

### 1.8 Apparence

- Modèle 3D, peinture.
- **Vue mécanique** : organes visibles, colorés selon leur état (charge, effort, régime). C'est l'outil de mise au point.

## 2. Comment simuler sa physique

### 2.1 Principes

- **Pas fixe**, découplé de l'affichage. Le rendu interpole.
- **Le moteur physique (Avian) gère** les corps rigides lourds (châssis, caisses, tourelle, benne), leurs collisions et leurs articulations internes.
- **Notre code gère** tout ce qui est raide, petit ou spécifique aux véhicules : pneus, masses non suspendues, rotation des roues, transmission, hydraulique, interaction avec le sol. C'est du calcul pur, testable sans moteur de jeu.
- **Sous-pas** : ces calculs raides tournent plusieurs fois par pas de physique. Le châssis est vu comme figé pendant les sous-pas, et la somme des efforts lui est appliquée une seule fois. Une roue dure à pas fixe rebondit ; un pneu élastique en sous-pas absorbe.

### 2.2 Masses non suspendues

- Chaque roue indépendante a son propre état vertical (position, vitesse).
- Chaque essieu rigide a un état de débattement et de roulis.
- Ils sont reliés au châssis par la suspension et au sol par le pneu : **deux ressorts en série**. On obtient ainsi les transferts de charge, le battement de roue et l'absorption des chocs de façon naturelle.

### 2.3 Contact avec le sol

- Une **requête de sol générique** (point, normale, matériau, vitesse du support) que toutes les roues et chenilles utilisent.
- Le terrain y répond analytiquement depuis la grille de hauteurs ; le reste (rochers, plateaux, rampes, autres véhicules) par lancer de forme dans le moteur physique.
- **Empreinte étendue** : un pneu sur un rocher ne touche pas en un seul point. Plusieurs échantillons sur la bande de roulement donnent la bonne raideur et la bonne direction d'effort quand on franchit une marche.
- **Chenille** : une empreinte continue le long du brin inférieur, répartie entre les galets selon la suspension.
- Les pièces autres que les pneus (carter, pont, bas de caisse) touchent le décor par leurs volumes de collision. Restitution nulle et frottement par matériau : un choc sur la caisse ne fait pas rebondir.

### 2.4 Efforts du pneu

- Chaque roue **tourne** : vitesse angulaire, inertie, couples moteur et de frein.
- **Effort longitudinal et latéral** : fonctions du taux de glissement et de l'angle de dérive (modèle à brosse ou équivalent), bornées par une ellipse d'adhérence qui dépend de la charge et du sol.
- **Relaxation** : l'effort s'établit sur une courte distance de roulement, pas instantanément.
- **Basse vitesse** : sous quelques km/h, le glissement n'a plus de sens. On bascule progressivement sur une contrainte de vitesse qui tient le véhicule à l'arrêt en pente sans trembler.
- **Pression des pneus** : elle modifie la raideur, le rayon sous charge, la surface d'empreinte, donc l'adhérence et la pression au sol.

### 2.5 Sol et pression au sol (terramécanique)

- Chaque cellule du terrain porte un **matériau** : roche, gravier, terre, boue, sable, neige.
- **Sol dur** : adhérence et résistance au roulement par matériau.
- **Sol meuble** : relation pression ↔ enfoncement, et cisaillement du sol sous l'effort de traction (modèles de type Bekker et Janosi).
- **Pression au sol** = charge / surface d'empreinte. Elle décide de l'enfoncement : un pneu sous-gonflé ou une chenille large s'enfonce moins.
- **Conséquences** : l'enfoncement augmente la résistance au roulement, le patinage creuse, la motricité dépend de ce que le sol peut encaisser.
- **Terrain déformable (plus tard)** : enfoncement et patinage modifient réellement la grille de hauteurs, avec une reconstruction progressive des zones touchées. Le code du véhicule ne change pas : il lit déjà le sol via la requête générique.

### 2.6 Chaîne de traction

- Un **graphe d'organes avec leurs inerties** : moteur → embrayage/convertisseur → boîte → transfert → différentiels → roues ou barbotins.
- Les différentiels imposent leurs relations de vitesse et de couple :
  - un différentiel ouvert laisse patiner la roue délestée ;
  - un différentiel bloqué impose la même vitesse aux deux roues ;
  - un autobloquant se situe entre les deux.
- Les liaisons raides (embrayage collé, différentiel bloqué) sont résolues de façon implicite à chaque sous-pas, pour rester stables.
- **Transmission hydrostatique** : la pompe et les moteurs appartiennent au circuit hydraulique. La vitesse suit la commande dans la limite du débit et de la pression ; la puissance est prélevée sur le moteur.

### 2.7 Hydraulique et organes mobiles

- À chaque pas, chaque organe demande un débit selon sa commande. La pompe fournit selon le régime moteur, puis on partage. La pression monte avec la charge jusqu'au tarage.
- **Vérins et moteurs** produisent des efforts réels sur les articulations : une benne pleine monte plus lentement, une flèche chargée peut caler.
- **Représentation des pièces mobiles** (bras de pelle, godet) : corps articulés dans le moteur physique, ou pièces pilotées dont on calcule les réactions sur le châssis. La différence de masse entre un godet et une tourelle rend la question délicate ; un prototype tranchera avant la pelle.

### 2.8 Masse variable

Chargement, carburant, liquide transporté et véhicules arrimés ajoutent leur masse et leur centre de gravité. Le total est recalculé quand l'une de ces contributions change. Le ballottement d'un liquide est une contribution dynamique optionnelle.

### 2.9 Dommages

L'énergie des chocs subis par les volumes de collision s'accumule en dommages, par zone si nécessaire. Les dommages dégradent la puissance, la direction ou les organes touchés.

### 2.10 Validation

- **Tests unitaires** des calculs purs : pneu, différentiels, boîte, hydraulique, terramécanique.
- **Bancs d'essai automatisés** sans affichage : sol plat, tôle ondulée, marche, pente, rochers. On y vérifie le maintien à l'arrêt en pente, l'absence de rebond, l'équilibre des charges et le comportement des différentiels.
- **Stations du terrain d'essai** pour le ressenti, avec la vue mécanique et la télémétrie : charge et pression au sol par roue, glissement, couple, régime.

### 2.11 Performance

- Un seul pas de requêtes de sol par point de contact et par pas de physique ; les sous-pas n'utilisent que du calcul.
- Un véhicule à l'arrêt, sans commande ni liaison active, s'endort et ne coûte rien.
- Le budget par véhicule est mesuré dès le premier prototype, en build optimisé.
