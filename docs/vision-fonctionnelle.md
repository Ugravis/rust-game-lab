# Vision fonctionnelle

Statut : **brouillon à valider**. Ce que le joueur doit pouvoir faire : le cahier des charges du résultat. La version navigateur du jeu a déjà atteint une bonne partie de ces fonctionnalités ; elle sert de preuve de ce qui est voulu, **pas de modèle technique**. Chaque fonctionnalité est conçue ici depuis zéro, proprement, au moment où on la construit.

But de ce document : avoir la vue d'ensemble dès le départ, pour que chaque brique soit pensée avec celles qui viendront après, au lieu d'empiler les fonctionnalités.

Légende : ● acquis dans la version navigateur (à atteindre) · ○ nouveau (au-delà).

## 1. Monde

- ● Terrain procédural : plaines, collines, montagnes, lacs ; graine reproductible.
- ● Terrain d'essai : stations d'obstacles (marches, bosses, ondulations, bosses de ski, rondins, rochers, rampes, fossés, tranchées, pentes, route de montagne en lacets, sols durs et cassants).
- ● Cycle jour/nuit et saisons.
- ○ Matériaux de sol (roche, terre, boue, sable, neige) qui changent l'adhérence et l'enfoncement.
- ○ Terrain déformable : ornières, creusement, terrassement.

## 2. Véhicules

- ● Flotte variée : voitures, 4x4, fourgons, camions, tracteurs de semi, engins articulés, chenillés, pelle. Voir [vehicules/familles.md](vehicules/familles.md).
- ● Remorques et semi-remorques, toutes de vrais véhicules sans moteur.
- ● Deux niveaux par modèle : véhicule d'essai (mécanique visible) et véhicule dessiné (modèle 3D), avec la même mécanique.
- ● Plusieurs exemplaires d'un même modèle, chacun avec son propre état.
- ○ Familles proposées : engins agricoles, tractopelle, tombereau, bulldozer, mini-pelle, chenillé articulé…

## 3. Conduite

- ● Accélérateur, frein, direction, frein à main, contact moteur.
- ● Boîte automatique, gamme courte, transmission intégrale, blocages de différentiel.
- ● Direction arrière, direction articulée, direction par chenilles.
- ● Pression des pneus réglable.
- ● Phares, gyrophare.
- ● Mode travail : les commandes pilotent l'équipement au lieu de la conduite.
- ○ Boîte manuelle, embrayage.

## 4. Liaisons

Voir [vehicules/liaisons.md](vehicules/liaisons.md).

- ● Attelage de remorques : boule, crochet, col de cygne, sellette, avec règles de compatibilité.
- ● Barre de remorquage entre deux véhicules.
- ● Treuil : choix d'un point d'ancrage à portée, enroulement et déroulement, tension affichée, force limitée, câble qui suit le relief.
- ● Porte-engins : rampes, montée d'un véhicule sur le plateau, arrimage.
- ○ Treuil arrière, poulie de renvoi, sangle de remorquage, dolly.

## 5. Engins et équipements

- ● Benne basculante.
- ● Tourelle / cabine pivotante.
- ● Châssis articulé.
- ○ Circuit hydraulique réel (débit, pression, puissance prélevée sur le moteur).
- ○ Pelle complète : flèche, balancier, godet, creusement du terrain.
- ○ Chargeur (bras + godet), lame, stabilisateurs.

## 6. Ressources et logistique

- ● Carburant : consommation selon le régime et les options engagées, panne sèche, consommation au ralenti, jauge.
- ● Pompe à carburant sur la carte : approche, maintien d'une touche, remplissage progressif.
- ● Chargement de marchandises sur des sites dédiés : masse et centre de gravité du véhicule modifiés.
- ● Citerne : chargement liquide.
- ● Dommages par chocs, panne au-delà d'un seuil, atelier de réparation.
- ○ Sauvegarde de la partie (positions, chargements, état des véhicules).

## 7. Joueur

- ● À pied : marche, accroupi, lampe à main.
- ● Monter dans un véhicule et en descendre, ouvrir et fermer les portes.
- ● Intérieurs habitables (fourgon aménagé, caravane) : déplacement dans la cabine, portes et placards, interrupteurs, conversion en couchage.
- ● Vol libre (outil).
- ● Interactions contextuelles avec une invite et une touche.

## 8. Caméras

- ● Poursuite (orbite autour du véhicule, recentrage).
- ● Vue cockpit, avec affichage tête haute sur le tableau de bord.
- ● Vue arrière pour un véhicule remorqué.
- ● Vue d'ensemble de la carte.

## 9. Interface

- ● Panneaux d'information : véhicule (masse, vitesse), suspensions (débattement, charge par roue), transmission, treuil, barre de remorquage.
- ● Menu rapide (actions du moment).
- ● Pause, écran d'accueil.
- ● Bilingue français / anglais.
- ○ Interfaces de jeu complètes (sans dépendance aux outils de développement).

## 10. Garage

- ● Peinture par zones, thèmes, motifs, finitions, couleur des feux.
- ● Choix des attelages.
- ● Aménagements intérieurs.

## 11. Outils de développement

- ● Panneau de réglages en direct, préréglages, recherche.
- ● Vue mécanique « rayons X » : organes colorés selon leur état.
- ● Plans techniques des véhicules (vues orthographiques).
- ● Visionneuses d'assets (pièces, zones de peinture).
- ● Chaîne Blender → jeu : modèles, palette de couleurs partagée, kit de pièces communes, enveloppes de collision.

## 12. Hors périmètre

- Contrôles tactiles et parité mobile.
