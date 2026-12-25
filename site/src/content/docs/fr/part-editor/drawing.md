---
title: "Dessiner une pièce"
description: "L'éditeur de pièce : outils, lignes, opérations sur le maillage."
sidebar:
  order: 1
---

L'éditeur de pièce travaille sur un fichier `.dat`, ligne par ligne. On l'ouvre avec un fichier `.dat`, avec `tessera-studio part brique.dat`, ou depuis l'écran d'accueil avec **Nouvelle pièce**.

## Outils

| Outil | Fait |
|---|---|
| **Sélectionner** | choisit un sommet, une ligne ou une face ; **Filtre** limite ce qu'un clic peut choisir |
| **Ajouter une ligne** | ajoute une ligne à la pièce |
| **Déplacer** (**G**) | déplace la sélection ; avec plusieurs sommets, ils bougent ensemble |
| **Échelle** | met la sélection à l'échelle |

Glisser un sommet le déplace dans le plan face à la caméra, aimanté à la grille. Les [raccourcis](/tessera-studio/fr/reference/shortcuts/#éditer-une-pièce) listent la souris et les touches.

## La liste des lignes

L'onglet **Contenu de la pièce** liste les lignes du fichier par groupes, avec leur nombre ; l'onglet **Texte LDraw** montre le fichier en texte. Une ligne se choisit dans la liste, se supprime ou se modifie là. **Remplacer par** et **Tout remplacer** changent une couleur ou un sous-fichier dans la sélection ou partout.

## Opérations sur le maillage

| Opération | Fait |
|---|---|
| **Edger** | ajoute automatiquement les arêtes et les lignes conditionnelles d'un maillage |
| **Fusionner** | rapproche des sommets proches |
| **Unificator** | soude des sommets proches |
| **Orienter** | fait tourner toutes les faces dans le même sens |
| **Couper** / **En triangle** | répare un quadrilatère non plan ou non convexe |

Chaque opération s'annule avec **Ctrl / Cmd + Z**.

## En-tête

L'en-tête (`0 Name:`, `Author:`, `!LDRAW_ORG`, `!LICENSE`, mots-clés, historique) a son propre onglet (**Fichier**). Voir les [vérifications](/tessera-studio/fr/part-editor/checks/) pour ce qui est contrôlé.

## Pièces de la bibliothèque et les vôtres

Une pièce de la bibliothèque s'ouvre en lecture seule : enregistrez-en une copie pour la modifier. Une pièce de votre cru est marquée **Un fichier de l'utilisateur**.
