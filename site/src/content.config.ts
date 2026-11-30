import { defineCollection } from 'astro:content';
import { glob } from 'astro/loaders';
import { z } from 'astro/zod';

const faq = defineCollection({
  loader: glob({ pattern: '*.md', base: './src/content/faq' }),
  schema: z.object({
    question: z.string(),
    /** Position on the page; the front page shows the first five. */
    order: z.number().int().positive(),
  }),
});

export const collections = { faq };
