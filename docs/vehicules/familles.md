# Familles de véhicules

Arbre généalogique des véhicules du jeu : comment ils se ramifient, ce que chaque branche apporte et quelles options s'y greffent. Sert à concevoir les véhicules comme une composition (une branche = une combinaison de briques), pas comme une liste de cas particuliers.

Légende :
- ● **acquis** : existe déjà dans la version navigateur, c'est un résultat à atteindre ici.
- ○ **proposé** : famille ou option cohérente avec les briques existantes, pas encore faite.
- **(G)** option **globale** : peut s'appliquer à n'importe quelle branche (si le gabarit le permet).
- **(L)** option **locale** : n'a de sens que pour une branche donnée.

## 1. Vue d'ensemble

```mermaid
flowchart LR
    V[Véhicule terrestre]
    V --> R[Automoteurs à roues]
    V --> C[Automoteurs à chenilles]
    V --> T[Remorqués]

    R --> R1[Châssis monobloc<br/>roues directrices]
    R --> R2[Châssis articulé<br/>direction par vérins]
    R --> R3[Direction par ripage<br/>roues fixes]

    R1 --> R1a[Suspension indépendante]
    R1 --> R1b[Essieux rigides]
    R1 --> R1c[Engins à châssis rigide ○]

    C --> C1[Transporteurs]
    C --> C2[Pousseurs / chargeurs]
    C --> C3[Excavation]
    C --> C4[Chenillé articulé ○]

    T --> T1[À timon]
    T --> T2[Col de cygne]
    T --> T3[Semi-remorques]
    T --> T4[Dolly ○]
```

## 2. Arbre détaillé

```
Véhicule terrestre
│
├── AUTOMOTEURS À ROUES
│   │
│   ├── Châssis monobloc, roues directrices (Ackermann)
│   │   │
│   │   ├── Suspension indépendante
│   │   │   ├── Voiture de course ●            propulsion, moteur central
│   │   │   ├── Berline compacte ●             traction, moteur transversal
│   │   │   ├── 4x4 type SUV ●                 transmission intégrale
│   │   │   └── Fourgon ●                      2 roues motrices
│   │   │
│   │   ├── Essieux rigides
│   │   │   ├── Légers (≤ 3,5 t)
│   │   │   │   ├── 4x4 à essieux rigides ●    pick-up tout-terrain classique
│   │   │   │   └── Fourgon 4x4 aménagé ●      camping-car, intérieur habitable
│   │   │   ├── Porteurs lourds
│   │   │   │   ├── Camion tout-terrain 6x6 ●
│   │   │   │   ├── Porteur routier 6x4 ●
│   │   │   │   ├── Militaire 10x10 ●
│   │   │   │   └── Camion benne 6x4 ○         benne basculante
│   │   │   └── Tracteurs de semi-remorque
│   │   │       ├── Tracteur routier 4x2 ●     sellette basse
│   │   │       └── Tracteur lourd 6x4 ●       sellette combinée
│   │   │
│   │   └── Engins à châssis rigide ○
│   │       ├── Tracteur agricole ○            prise de force, attelage 3 points
│   │       ├── Tractopelle ○                  chargeur avant + bras de pelle arrière, stabilisateurs
│   │       ├── Chariot télescopique ○         4 roues directrices, mode crabe, flèche télescopique
│   │       └── Pelle sur pneus ○              tourelle 360°, stabilisateurs, lame
│   │
│   ├── Châssis articulé, direction par vérins au point d'articulation
│   │   ├── Chargeuse sur pneus ●              (bras et godet ○)
│   │   ├── Tombereau articulé 6x6 ○           benne, balancier arrière
│   │   ├── Dumper de chantier ○               petite benne, avant ou pivotante
│   │   └── Niveleuse ○                        lame centrale, tandem arrière
│   │
│   └── Direction par ripage, roues fixes
│       └── Mini-chargeuse ○                   même pilotage que les chenilles, sur roues
│
├── AUTOMOTEURS À CHENILLES  (direction par différence de vitesse des chenilles)
│   │
│   ├── Transporteurs
│   │   ├── Porteur chenillé à bogies ●        transmission hydrostatique
│   │   ├── Porteur à bogies rapide ●          transmission mécanique
│   │   ├── Porteur chenillé à benne ●         benne basculante, hydrostatique
│   │   └── Porteur léger à cabine pivotante ● tourelle, transmission mécanique
│   │
│   ├── Pousseurs / chargeurs
│   │   ├── Chargeuse sur chenilles ●          (godet ○)
│   │   ├── Bulldozer ○                        lame, ripper arrière
│   │   └── Chargeuse compacte sur chenilles ○ chenilles caoutchouc
│   │
│   ├── Excavation
│   │   ├── Pelle hydraulique moyenne ●        tourelle (flèche, balancier, godet ○)
│   │   └── Mini-pelle ○                       chenilles caoutchouc, lame, flèche déportée
│   │
│   └── Chenillé articulé ○                    deux caisses reliées, direction par vérins (neige, marais)
│
└── REMORQUÉS  (sans moteur : même train roulant que les automoteurs)
    │
    ├── À timon
    │   ├── Boule
    │   │   ├── Remorque compacte ●
    │   │   └── Porte-voiture ●                rampes, arrimage
    │   └── Anneau / crochet
    │       ├── Remorque utilitaire bâchée ●   2 essieux
    │       ├── Remorque de camion ●           2 essieux, avant-train pivotant
    │       └── Remorque basculante ○
    │
    ├── Col de cygne (sur le plateau d'un pick-up)
    │   └── Caravane ●                         intérieur habitable
    │
    ├── Semi-remorques (sellette)
    │   ├── Fourgon ●                          sellette basse
    │   ├── Citerne ●                          chargement liquide, sellette haute
    │   ├── Surbaissée porte-engins ●          rampes, treuil
    │   ├── Plateau porte-engins ●             rampes
    │   └── Semi benne ○
    │
    └── Dolly ○                                 avant-train de liaison : semi derrière un porteur, trains doubles
```

## 3. Ce qui distingue les branches

Chaque niveau de l'arbre correspond à un choix de brique. Une nouvelle famille est une nouvelle combinaison, rarement une nouvelle brique.

| Niveau | Choix | Briques |
|---|---|---|
| Propulsion | roues, chenilles, aucune (remorqué) | roue + pneu, chenille + barbotin, rien |
| Structure | monobloc, articulé, avec tourelle | 1 corps, 2 corps + articulation, corps + couronne d'orientation |
| Suspension | indépendante, essieu rigide, balancier/tandem, bogies, galets, sans suspension (élasticité du pneu seule) | voir [definition.md](definition.md) |
| Direction | roues directrices (1 à n essieux), articulation, ripage | géométrie Ackermann, vérins, différence de vitesse |
| Transmission | mécanique, hydrostatique | arbres + différentiels, pompe + moteurs hydrauliques |
| Équipement | benne, tourelle, bras, lame… | ensembles actionnés (vérins, moteurs hydrauliques) |

## 4. Options

### Globales (G)

S'appliquent à toute branche dont le gabarit le permet.

| Option | État | Remarque |
|---|---|---|
| Treuil(s), avant et/ou arrière | ● avant, ○ arrière | plusieurs par véhicule possible |
| Points de remorquage (anneaux) | ● | servent au treuil et à la barre |
| Attelage (type selon gabarit) | ● | voir [liaisons.md](liaisons.md) |
| Réservoir de carburant | ● | capacité et emplacement propres à chaque véhicule |
| Soute / plateau de chargement | ● | masse et centre de gravité variables |
| Gyrophare, éclairage | ● | |
| Intérieur habitable / aménagement | ● (fourgon, caravane) | |
| Peinture, thèmes, motifs | ● | |
| Dommages | ● | |
| **Circuit hydraulique** (pompe sur prise de force) | ○ | capacité globale : tout véhicule peut en avoir un ; il alimente les organes locaux ci-dessous |

### Locales (L)

| Option | Branches concernées | État |
|---|---|---|
| Transmission intégrale enclenchable, gamme courte, blocages de différentiel | roues | ● |
| Direction arrière (contre-braquage, crabe) | roues, essieux directeurs multiples | ● contre-braquage, ○ crabe |
| Pression des pneus réglable | roues | ● |
| Essieux relevables | porteurs lourds, semi-remorques | ○ |
| Balancier / tandem | essieux rigides lourds, tombereau, niveleuse | ○ |
| Vérins de direction articulée | châssis articulés, chenillé articulé | ● (modèle simplifié) |
| Transmission hydrostatique ou mécanique | chenilles (et engins à roues ○) | ● |
| Largeur des patins (pression au sol) | chenilles | ○ |
| Tourelle (couronne d'orientation, moteur hydraulique) | pelles, porteur à cabine pivotante, pelle sur pneus ○ | ● rotation, ○ hydraulique réelle |
| Benne basculante (vérin) | porteur chenillé ●, camion benne ○, tombereau ○, dumper ○, remorques ○ | ● cinématique, ○ hydraulique réelle |
| Bras de chargeur + godet | chargeuses, tractopelle | ○ |
| Flèche, balancier, godet (+ attache rapide d'outils) | pelles, tractopelle | ○ |
| Lame (frontale, centrale, ripper) | bulldozer, niveleuse, mini-pelle | ○ |
| Stabilisateurs | pelle sur pneus, tractopelle, grue | ○ |
| Sellette (basse, haute, combinée) | tracteurs de semi | ● |
| Col de cygne (rotule sur plateau) | pick-up | ● |
| Rampes + arrimage | porte-voiture, porte-engins | ● |
| Chargement liquide | citerne | ● (masse), ○ ballottement |

Vérins et tourelle : le **circuit hydraulique** est une capacité globale, les **organes** (vérin de benne, moteur de tourelle, vérins de bras) sont locaux à un équipement. Un même circuit alimente plusieurs organes et partage son débit entre eux.
