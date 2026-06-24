/**
 * Central motion system (PRD §9.2). Components import these — never inline
 * magic numbers. Durations in seconds (Framer Motion / `motion`).
 */
import type { Transition, Variants } from "motion/react";

export const duration = {
  micro: 0.14, // hover, toggle, press
  standard: 0.24, // enter/exit, panel, list item
  expressive: 0.45, // route change, focus/break overlay
} as const;

export const easing = {
  out: [0.22, 1, 0.36, 1] as const, // easeOutExpo-ish (entrances)
  in: [0.4, 0, 1, 1] as const, // exits
};

export const spring: Transition = {
  type: "spring",
  stiffness: 260,
  damping: 30,
};

/** Standard fade+rise for cards / panels. */
export const fadeRise: Variants = {
  hidden: { opacity: 0, y: 8 },
  visible: { opacity: 1, y: 0, transition: { duration: duration.standard, ease: easing.out } },
  exit: { opacity: 0, y: 8, transition: { duration: duration.micro, ease: easing.in } },
};

/** Container that staggers its children (timelines, lists). */
export const staggerContainer: Variants = {
  hidden: {},
  visible: { transition: { staggerChildren: 0.04, delayChildren: 0.02 } },
};

export const staggerItem: Variants = {
  hidden: { opacity: 0, y: 6 },
  visible: { opacity: 1, y: 0, transition: { duration: duration.standard, ease: easing.out } },
};

/** Focus Mode entrance — the world narrows (PRD §9.2 signature moment). */
export const focusEntrance: Variants = {
  hidden: { opacity: 0, scale: 0.96, filter: "blur(8px)" },
  visible: {
    opacity: 1,
    scale: 1,
    filter: "blur(0px)",
    transition: { duration: duration.expressive, ease: easing.out },
  },
};

/** Spring for the sliding nav active-indicator (layout animation). */
export const navIndicator: Transition = {
  type: "spring",
  stiffness: 420,
  damping: 36,
};

/** Soft pulse for a live/active status dot (opacity + scale only). */
export const livePulse: Variants = {
  animate: {
    opacity: [0.55, 1, 0.55],
    scale: [1, 1.18, 1],
    transition: { duration: 2.4, repeat: Infinity, ease: "easeInOut" },
  },
};

/** A gentle breathing loop for the break ring. */
export const breathing: Variants = {
  animate: {
    scale: [1, 1.06, 1],
    opacity: [0.7, 1, 0.7],
    transition: { duration: 6, repeat: Infinity, ease: "easeInOut" },
  },
};
