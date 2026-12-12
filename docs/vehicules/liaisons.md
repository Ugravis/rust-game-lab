# Liaisons entre corps

Tout ce qui relie deux corps : un véhicule à une remorque, un véhicule à un autre, un véhicule au décor. Une seule notion dans le jeu (une liaison entre deux points d'ancrage), déclinée en plusieurs types.

Légende : ● acquis dans la version navigateur (résultat à atteindre) · ○ proposé.

## 1. Arbre

```
Liaison entre deux corps
│
├── Attelages (articulation rigide, la charge passe par la liaison)
│   ├── Boule ●                    remorques légères
│   ├── Anneau / crochet ●         remorques à timon lourdes
│   ├── Combiné boule + crochet ●
│   ├── Col de cygne ●             rotule au-dessus de l'essieu arrière d'un pick-up
│   ├── Sellette ●                 basse, haute, combinée (semi-remorques)
│   ├── Attelage 3 points ○        outils et remorques agricoles
│   └── Dolly ○                    avant-train : une sellette sur un timon
│
├── Barre de remorquage ●           véhicule → véhicule, triangle rigide, butées de repliage
│
├── Câbles (effort de traction seulement, jamais en poussée)
│   ├── Treuil ●                   enroulement motorisé, force limitée, glissement au-delà
│   ├── Poulie de renvoi ○         double la force, change la direction
│   └── Sangle de remorquage ○     câble souple élastique, sans treuil
│
├── Arrimage ●                      véhicule chargé sur un plateau, solidaire de celui-ci
│
└── Ancrages fixes du décor ●       bollard, rocher, souche, arbre (sangle de protection)
```

## 2. Compatibilités d'attelage (résultat à atteindre)

| Attelage sur le tracteur | Accepte |
|---|---|
| Boule | remorque compacte, porte-voiture |
| Crochet | remorque utilitaire, remorque de camion |
| Combiné | boule + crochet |
| Col de cygne (plateau du pick-up) | caravane |
| Sellette basse | semi fourgon |
| Sellette combinée | semi fourgon, citerne, surbaissée, plateau |

## 3. Comportements attendus

- **Proposition contextuelle** : quand un ancrage compatible est à portée et que la vitesse le permet, l'action est proposée. Même logique pour l'attelage, la barre et le treuil.
- **Occupation des ancrages** : un ancrage déjà utilisé n'est plus proposé (un plateau qui porte du chargement n'accepte pas de col de cygne, un anneau occupé par une remorque ne prend pas de barre).
- **Remorqué piloté par la liaison** : freinage par inertie, roues qui suivent, sans faux conducteur.
- **Limites physiques** : angle de mise en portefeuille, rupture de la barre, force maximale du treuil, câble qui épouse le relief.
- **Arrimage** : le véhicule chargé suit le plateau, sa masse s'ajoute à celle du porteur, il retrouve sa liberté au désarrimage.
