---
title: "Export"
description: "Exporter la notice en PDF ou en PNG."
sidebar:
  order: 4
---

**Exporter…** dans le mode Notice écrit les pages en **PDF** ou en images **PNG**.

| Réglage | Choix |
|---|---|
| **Pages** | *Toutes les pages*, *La page à l'écran*, *La sélection* (Ctrl / Cmd + clic sur les pages de la bande les choisit, Maj + clic choisit une plage), ou une *Plage* |
| **Paysage** | pages en paysage |
| **Langues** | un seul passage pour plusieurs langues (le compte indique *N pages × M langues*) |

Les pages sont d'abord dessinées, puis exportées ; un message de progression l'indique. Les fichiers sont écrits où vous le choisissez (le dossier `tessera-shots/` par défaut).

## Depuis un terminal

```sh
tessera-studio notice voiture.mpd voiture.pdf --per-page 4 --landscape
tessera-studio notice voiture.mpd pages/ --size 620x877
```

`--notice FICHIER` lit les réglages d'un `.notice.json` ; les autres options sont dans la [ligne de commande](/tessera-studio/fr/reference/command-line/).
