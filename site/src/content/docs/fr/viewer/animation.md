---
title: "Animation"
description: "La timeline, les clés, les coupes, les formules et l'animation de montage."
sidebar:
  order: 4
---

## Timeline

L'onglet **Timeline** anime la scène dans le temps : lecture, pause, retour au début, boucle, durée et images par seconde. Une **zone de travail** limite ce qui joue et boucle.

- Les **clés** fixent une valeur à un instant, avec une accélération ; on en ajoute une sur la sélection avec *Clé sur la sélection*.
- Les **coupes** passent d'une caméra de prise de vue à une autre. *Regarder par la caméra des coupes pendant la lecture* les suit.
- Un paramètre peut être piloté par une **formule** : une expression du temps `t` et d'autres paramètres, par exemple `35 + 10 * sin(t)`. L'aide liste les fonctions (`sin`, `cos`, `abs`, `min`, `max`, `clamp`, `lerp`, `smoothstep`, `noise`, `get("chemin")`, `if(…)`).

## Assemblage

L'onglet **Assemblage** règle la façon dont les pièces se réunissent ou s'éloignent :

| Réglage | Fait |
|---|---|
| **progression** | où en est la construction (0 écarté, 1 assemblé) |
| **Comment les pièces s'écartent** | par sous-modèle, ou radialement |
| **D'où partent les pièces** | éclaté, **ciel** (un nuage épars au-dessus du modèle), ou autour |
| **Ordre d'arrivée** | par étapes, par hauteur (le bas d'abord), ou de l'extérieur vers le centre |
| **distance de départ**, **décalage**, **rotation** | à quelle distance elles partent, combien leurs arrivées se chevauchent, combien elles tournent |

*Assembler* et *Désassembler* le jouent, et *durée* en règle la longueur. Chaque réglage peut recevoir des clés dans la timeline.

## Compositions

Une **composition** montre plusieurs caméras dans un cadre : des calques avec un masque (cadre, quatre coins, ellipse), une opacité, une bordure et des transitions, et des préréglages (empilé, bandes, grille).

## Échanger des éléments

Une animation, les caméras ou le décor peuvent être exportés et importés séparément (**Importer des éléments**) : la fenêtre dit ce qui sera fusionné, remplacé ou perdu.
