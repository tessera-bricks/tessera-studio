---
title: "Récupérer le travail non enregistré"
description: "La copie gardée pendant l'édition, et comment la reprendre après un plantage."
sidebar:
  order: 2.6
---

:::note
Cette page est écrite d'après le code de l'application. Vérifiez une commande dans l'application si elle compte pour vous.
:::

Pendant que vous éditez un modèle ou une pièce, Tessera garde une **copie de récupération** du travail non enregistré. C'est la seule copie de ce travail tant que vous n'enregistrez pas : ce n'est donc pas un cache. Enregistrer ou abandonner la supprime.

## Comment ça marche

- La copie est écrite **3 secondes** après votre dernière modification, en entier ou pas du tout : un plantage pendant l'écriture laisse la copie précédente intacte.
- Il y en a une par document, dans le dossier `recovery/` du dossier de réglages. Un nouveau modèle jamais enregistré en a une aussi (nommée *untitled*).
- Enregistrer le document, ou l'enregistrer sous un autre nom, supprime la copie.
- Elle n'existe que sur le bureau : un navigateur n'en garde aucune.

## Après un plantage

À la prochaine ouverture du document, un bandeau dit *Un brouillon non enregistré de … a été retrouvé*, avec son âge (par exemple *il y a 12 min*). Vous voyez la version enregistrée. Choisissez :

| Bouton | Effet |
|---|---|
| **Voir le brouillon** | Un aperçu en lecture seule, le fichier enregistré d'un côté et le brouillon de l'autre, avec une caméra commune. Il liste les différences : lignes ajoutées, modifiées, supprimées (pièces déplacées, ajoutées ou retirées dans un modèle). Rien ne change tant que vous n'avez pas choisi |
| **Récupérer** | Reprend le brouillon. C'est alors du travail non enregistré : enregistrez pour le garder |
| **Ignorer** ou **Ignorer le brouillon** | Supprime le brouillon |

L'écran de démarrage marque les fichiers qui ont un brouillon dans la liste des **Récents**, et le menu du fichier permet de s'en occuper sans l'ouvrir.

Vous pouvez aussi comparer avec votre fichier par **Fichier > Comparer** : voir [Enregistrer, exporter et comparer](/tessera-studio/fr/reference/save-export-compare/).
