---
title: "Contrôle de qualité"
description: "Collisions, rapport de la commande check, préparer un modèle pour la soumission."
sidebar:
  order: 4
---

## En construisant

Avec **Empêcher les chevauchements** actif, l'éditeur cherche les collisions dans tout le modèle quand on dépose une pièce, et la décale de quelques LDU pour la dégager. S'il n'y arrive pas en quelques essais, il demande de la déplacer à la main.

## Le rapport

`tessera-studio check <modèle>` examine un modèle et rapporte ses problèmes en texte, CSV ou JSON, avec un code de sortie qui fait échouer un script :

```sh
tessera-studio check voiture.mpd rapport.json --format json --fail-on warning
```

- `--rebrickable DOSSIER` ajoute les contrôles contre un export Rebrickable : les couples pièce et couleur qui existent vraiment.
- `--fail-on error|warning|never` choisit le niveau qui fait échouer la commande.

`make report MODEL=voiture.mpd` (depuis le dépôt) écrit un rapport HTML avec des images.

## Préparer la soumission

**Préparer pour la soumission…** dans l'éditeur de modèle construit un dossier à côté du fichier enregistré, à relire avant une soumission au Parts Tracker de LDraw. Tessera ne soumet rien. Pour une pièce, les [vérifications de l'éditeur de pièce](/tessera-studio/fr/part-editor/checks/) s'appliquent.

## Comparer deux fichiers

L'outil **Comparer** montre deux pièces ou deux modèles côte à côte, avec un rideau ou un partage gauche/droite, et liste les différences (en-tête, BFC, historique, triangles, arêtes conditionnelles) une à une avec **Suivant**.
