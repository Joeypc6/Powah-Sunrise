# Réacteur

Le réacteur est un générateur multi-blocs (FE) qui utilise l'Uraninite comme combustible principal.

Pour le construire, vous aurez besoin de 36 blocs de réacteur dans votre main et de les placer dans une zone 3X4 remplaçable, puis le réacteur se construira automatiquement.

Lorsque vous produisez de l'énergie, le réacteur chauffe et consomme donc plus rapidement le combustible tout en générant moins de FE/t. Vous devez donc le refroidir en utilisant un liquide de refroidissement comme l'eau, vous pouvez également utiliser un liquide de refroidissement solide comme la neige ou la glace pour plus de froid, le liquide de refroidissement solide nécessite un liquide de refroidissement pour fonctionner.

Gardez le tampon du réacteur plein de combustible pour une meilleure production.

Les matières carbonées comme le charbon, le bois..., amélioreront le rendement énergétique et ajouteront +180 °C de chaleur.

La redstone va accélérer la production et la consommation de carburant et ajouter +120 °C de chaleur.

Le réacteur s'arrête lorsqu'il est plein et démarre lorsqu'il a moins de 70 % d'énergie si le mode automatique est activé.

<GameScene zoom="3" interactive={true}>
  <ImportStructure src="scenes/reactor.snbt" />
</GameScene>

<RecipeFor id="powah:reactor_starter" />
<RecipeFor id="powah:reactor_basic" />
<RecipeFor id="powah:reactor_hardened" />
