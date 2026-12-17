export const meta = {
  name: 'product-then-design',
  description: 'Product team writes the video editor spec, then the design team makes four looks from it for the founder to choose from',
  phases: [{ title: 'Product' }, { title: 'Design' }],
}
const { idea, dir, teams } = args
phase('Product')
const spec = await workflow({ scriptPath: `${teams}\\product-team.js` }, { idea, dir })
phase('Design')
const design = await workflow({ scriptPath: `${teams}\\design-team.js` }, { dir })
return { spec, design }
