/**
 * FireTV shell adapter for Canvas.
 *
 * <p>Native widget renderers in this package are frozen legacy fallback code
 * pending removal gate (Wry/WebView Mu Gallery + Mycelium project pages proven
 * on the physical TV). They duplicate Mu/Web presentation and may only receive
 * crash/rollback safety fixes: do not add native widget types or new surfaces
 * on the native path. New presentation belongs in the Mu page or in the
 * {@code canvas.mu_surface@1} data-in contract. Inventory and migration matrix:
 * {@code docs/mu-gallery-coverage.md}.
 */
package dev.fpl.canvas;
