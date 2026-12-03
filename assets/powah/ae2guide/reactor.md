# Reactor

The Reactor is a multi-block (FE) generator that use Uraninite as main fuel.

To build it you will need 36 Reactor block in your hand and placing them in a 3X4 replaceable area, then the reactor will complete building itself automatically.

When Generating energy the reactor heats up causing it to consume fuel faster and generating less FE/t, so you need to cool it down using a coolant like water, also you can use a solid coolant like snow or ice for extra coldness, solid coolant require liquid coolant to work.

Keep the reactor buffer full of fuel for better production.

Carbon materials like coal, wood..., will improve the fuel efficiency and will add +180 C of heat.

Redstone will speed up the production and the fuel consumption and will add +120 C of heat.

The reactor will stop when is full and start when has less than 70% of energy if the auto mode is on.

<GameScene zoom="3" interactive={true}>
  <ImportStructure src="scenes/reactor.snbt" />
</GameScene>

<RecipeFor id="powah:reactor_starter" />
<RecipeFor id="powah:reactor_basic" />
<RecipeFor id="powah:reactor_hardened" />
