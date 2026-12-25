---
title: "Vérifications"
description: "Ce que l'éditeur de pièce signale dans les panneaux Problèmes et En-tête, et ce qu'il ne contrôle pas encore."
sidebar:
  order: 3
---

L'éditeur de pièce signale les anomalies dans les panneaux **Problèmes** et **En-tête**. Il s'inspire de LDPartEditor (LDPE). Les distances sont en LDU. Les faces à l'intérieur des sous-fichiers ne sont jamais examinées.

## Ce qui est vérifié

### Pendant l'édition

Les erreurs ont un point rouge et passent en premier, les avertissements un point orange.

| Problème | Signalé quand | Correction proposée |
|---|---|---|
| Ligne illisible | ni commentaire ni ligne dessinable : mauvais nombre de valeurs, nombre ou couleur invalide, type inconnu | aucune : modifier le texte |
| Ligne ou ligne conditionnelle de longueur nulle | les deux extrémités sont à moins de 0,000001 | supprimer |
| Triangle dégénéré | surface nulle | supprimer |
| Quadrilatère dégénéré | trois de ses coins sont alignés ou confondus | le remplacer par un triangle, ou supprimer s'il ne reste rien |
| Quadrilatère concave ou en nœud papillon | un coin tourne à l'opposé des autres | le couper en deux triangles |
| Quadrilatère non plan | plié de plus de 3° le long d'une diagonale | le couper en deux triangles |
| Trois coins presque alignés | un angle sous 0,025° ou au-dessus de 179,9° | aucune |
| Surface dans la couleur d'arête | triangle ou quadrilatère de couleur 24 | aucune |
| Sous-fichier aplati | sa matrice n'a pas de volume | aucune |
| Sous-fichier sans nom | ligne de type 1 sans nom de fichier | supprimer |
| Sous-fichier introuvable | absent de la bibliothèque (application de bureau seulement) | aucune |
| Pièce qui se cite elle-même | un sous-fichier porte le nom de la pièce | aucune |
| *Avertissement :* sous-fichier renommé | le fichier de la bibliothèque commence par `0 ~Moved to` (bureau seulement) | aucune |
| *Avertissement :* points de contrôle identiques | ligne conditionnelle qui ne sera jamais dessinée | supprimer |

### Avec « Tout vérifier »

| Problème | Signalé quand | Correction proposée |
|---|---|---|
| Jonction en T | un coin se trouve sur le bord d'une autre surface, à moins de 0,001 | relier les coins |
| Écrit deux fois | même type et mêmes coins à 0,0001 près, dans n'importe quel ordre, couleur ignorée (lignes conditionnelles : mêmes points de contrôle) ; ou même sous-fichier au même endroit | supprimer le second |
| Surfaces qui se recouvrent | deux triangles ou quadrilatères du même plan partagent une aire de plus de 0,01 | aucune : les deux peuvent être sélectionnés |

« Tout vérifier » ne s'exécute pas sur une pièce en lecture seule.

### En-tête

| Problème | Signalé quand |
|---|---|
| Pas de description | la première ligne n'est pas `0 <description>` |
| Pas de `Name:` | la ligne manque ou est vide |
| `Name:` différent du nom du fichier | comparé sans tenir compte de la casse |
| Pas de `Author:`, de `!LDRAW_ORG` ou de `!LICENSE` | la ligne manque ou est vide |

## Ce qui ne l'est pas encore

LDPE signale ces points, pas Tessera :

- une ligne conditionnelle invisible (ses deux plans sont identiques) ;
- un sous-fichier plat inversé ou mis à l'échelle sur son axe plat ;
- un `BFC INVERTNEXT` invalide, un `!TEXMAP` invalide, un sens de rotation `BFC CW` ;
- des majuscules ou une `/` dans le nom d'un sous-fichier, une espace dans un nom de fichier ;
- les commandes héritées de MLCad, les commandes non officielles, les couleurs tramées, les commandes `TODO` et de déclaration de sommets ;
- dans l'en-tête : les déclarations en double, mal placées ou séparées (auteur, nom, type, licence, BFC, catégorie, mots-clés, aide, historique, commentaires), un historique dans le désordre, la description d'une sous-pièce sans `~`, un nom et un type qui ne correspondent pas.

Deux contrôles de LDPE sont écartés volontairement, parce que des pièces officielles les déclenchent : un quadrilatère légèrement plié (1° à 3°), et une couleur autre que 24 sur une ligne (les pièces à motif l'utilisent).
